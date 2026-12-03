//! AST node definitions.
//!
//! - Every node lives in one list ([`Root::nodes`]), linked by [`NodeId`]s to its parent, next sibling and children:
//!   a formatter walks up and down and keys its own tables by `NodeId`.
//! - No cooked values: names, attribute values, text and references are [`Span`]s into the original source.
//!   Entities are never decoded.
//! - Facts a printer would otherwise re-derive from the source or the tag table
//!   (whitespace around text, how a tag was written) are fields; spans that follow from others are methods
//!   ([`Attribute::span`], [`Element::span`], [`Name::namespace_prefix`]).
//! - Formatter policy (whitespace sensitivity) stays out.

use std::num::NonZeroU32;

use oxc_allocator::{ArenaBox, ArenaVec};

use crate::span::Span;
use bitflags::bitflags;

/// The parsed document.
#[derive(Debug)]
pub struct Root<'a> {
    /// Every node, in document order; the first is the document itself ([`NodeId::DOCUMENT`]).
    pub nodes: ArenaVec<'a, Node<'a>>,
}

impl<'a> Root<'a> {
    /// The children of `id`, in order.
    pub fn children(&self, id: NodeId) -> impl Iterator<Item = (NodeId, &Node<'a>)> {
        std::iter::successors(self[id].first_child, |&child| self[child].next)
            .map(|child| (child, &self[child]))
    }
}

impl<'a> std::ops::Index<NodeId> for Root<'a> {
    type Output = Node<'a>;

    fn index(&self, id: NodeId) -> &Node<'a> {
        &self.nodes[id.index()]
    }
}

/// A node's index in [`Root::nodes`]; `Option<NodeId>` is 4 bytes.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeId(NonZeroU32);

impl NodeId {
    pub const DOCUMENT: Self = Self(NonZeroU32::MIN);

    /// # Panics
    /// When `index` does not fit in `u32` (the parser rejects sources that large first).
    pub fn from_index(index: usize) -> Self {
        Self(NonZeroU32::new(u32::try_from(index + 1).unwrap()).unwrap())
    }

    pub fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

#[derive(Debug)]
pub struct Node<'a> {
    pub kind: NodeKind<'a>,
    pub span: Span,
    /// `None` for the document only.
    pub parent: Option<NodeId>,
    pub next: Option<NodeId>,
    pub first_child: Option<NodeId>,
    pub last_child: Option<NodeId>,
}

#[derive(Debug)]
pub enum NodeKind<'a> {
    /// Holds: XML declaration (optional), comments, processing instructions,
    /// DOCTYPE (optional), exactly one element. Whitespace-only text between
    /// these are not a Node
    Document,
    /// `<?xml version="1.0"?>`, only at offset 0.
    XmlDeclaration(ArenaBox<'a, XmlDeclaration<'a>>),
    Element(ArenaBox<'a, Element<'a>>),
    /// Character data between markup, never empty. Whitespace-only text is kept.
    Text(Text),
    Comment(Comment),
    DocType(ArenaBox<'a, DocType>),
    Cdata(Cdata),
    ProcessingInstruction(ProcessingInstruction),
    /// `&amp;`, `&#10;`, `&#x1F;`.
    Reference(Reference),
}

/// <https://www.w3.org/TR/xml/#dt-xmldecl>
#[derive(Debug)]
pub struct XmlDeclaration<'a> {
    /// The pseudo-attributes (`version`, `encoding`, `standalone`).
    pub attributes: ArenaVec<'a, Attribute>,
}

bitflags! {
    // https://github.com/SAP/app-studio-toolkit/blob/main/projects/xml-tools/packages/parser/lib/parser.js#L90-L95
    // chardata = TEXT or WHITESPACE
    // https://www.w3.org/TR/xml/#NT-content
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ContentKinds: u8 {
        const ELEMENT    = 0b0000_0001;
        const TEXT       = 0b0000_0010;
        const WHITESPACE = 0b0000_0100;
        const REFERENCE  = 0b0000_1000;
        const CDATA      = 0b0001_0000;
        const PI         = 0b0010_0000;
        const COMMENT    = 0b0100_0000;
    }
}

/// <https://www.w3.org/TR/xml/#sec-starttags>
#[derive(Debug)]
pub struct Element<'a> {
    /// The tag name as written.
    pub name: Name,
    pub attributes: ArenaVec<'a, Attribute>,
    /// `<name …>`, including the `/>` when written.
    pub start_tag: Span,
    /// The start tag ends with `/>`.
    pub self_closing: bool,
    /// The end tag as written. `None` for self-closed elements.
    pub end_tag: Option<EndTag>,
    /// What kind of children this element contains.
    pub kinds: ContentKinds,
}

impl Element<'_> {
    /// The text between the start and end tag. Is empty and starts at
    /// `start_tag` when `self_closing`.
    pub fn span(&self) -> Span {
        Span::new(
            self.start_tag.end,
            self.end_tag.map_or(self.start_tag.end, |end_tag| end_tag.span.start),
        )
    }
}

/// <https://www.w3.org/TR/xml/#dt-etag>
#[derive(Clone, Copy, Debug)]
pub struct EndTag {
    /// `</name>`.
    pub span: Span,
    /// The name as written, which may NOT differ in case from the start tag.
    /// [`DiagnosticKind::MismatchedEndTag`]
    pub name: Span,
}

/// A qualified name, split by `:`
/// <https://www.w3.org/TR/xml/#sec-common-syn>
#[derive(Clone, Copy, Debug)]
pub struct Name {
    pub span: Span,
    /// Where the local name starts or `span.start` when there is none.
    pub local_start: u32,
}

impl Name {
    /// The part before the first `:`; `None` when the name has no colon.
    ///
    /// `Some` exactly when there is a colon, so span can be empty (`:a`).
    /// [`Name::local`] can also be empty (`b:`).
    pub fn namespace_prefix(self) -> Option<Span> {
        (self.local_start > self.span.start)
            .then(|| Span::new(self.span.start, self.local_start - 1))
    }

    /// The part after the first `:`, or the whole name.
    pub fn local(self) -> Span {
        Span::new(self.local_start, self.span.end)
    }
}

/// <https://www.w3.org/TR/xml/#NT-Attribute>
#[derive(Clone, Copy, Debug)]
pub struct Attribute {
    pub name: Name,
    pub value: Literal,
}

impl Attribute {
    /// The name to the value's closing quote.
    pub fn span(&self) -> Span {
        Span::new(self.name.span.start, self.value.span.end + 1)
    }
}

/// A quoted literal.
/// <https://www.w3.org/TR/xml/#d0e888>
#[derive(Clone, Copy, Debug)]
pub struct Literal {
    /// The value without its quotes.
    pub span: Span,
    pub quote: Quote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quote {
    Single,
    Double,
}

impl Quote {
    pub(crate) const fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            b'\'' => Some(Self::Single),
            b'"' => Some(Self::Double),
            _ => None,
        }
    }

    pub(crate) const fn byte(self) -> u8 {
        match self {
            Self::Single => b'\'',
            Self::Double => b'"',
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Text {
    /// The node's span without leading and trailing XML whitespace.
    pub content: Span,
    pub leading: Whitespace,
    pub trailing: Whitespace,
}

impl Text {
    pub fn is_whitespace_only(&self) -> bool {
        self.content.is_empty()
    }
}

/// A whitespace run at an edge of a [`Text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whitespace {
    None,
    /// No line break.
    Space,
    /// Contains a line break.
    Newline,
    /// Two or more blank lines.
    BlankLine,
}

/// <https://www.w3.org/TR/xml/#NT-CData>
#[derive(Clone, Copy, Debug)]
pub struct Comment {
    /// Between `<!--` and `-->`.
    pub content: Span,
}

#[derive(Clone, Copy, Debug)]
pub struct Cdata {
    /// Between `<![CDATA[` and `]]>`.
    pub content: Span,
}

/// <https://www.w3.org/TR/xml/#dt-pi>
#[derive(Clone, Copy, Debug)]
pub struct ProcessingInstruction {
    /// End of the target, after `<?`.
    pub target_end: u32,
    /// Start of the data, ends before `?>`.
    pub data_start: u32,
}

impl ProcessingInstruction {
    pub fn target(self, node: Span) -> Span {
        Span::new(node.start + 2, self.target_end)
    }

    pub fn data(self, node: Span) -> Span {
        Span::new(self.data_start, node.end - 2)
    }
}

/// <https://www.w3.org/TR/xml/#NT-doctypedecl>
#[derive(Clone, Copy, Debug)]
pub struct DocType {
    pub name: Span,
    pub external_id: Option<ExternalId>,
    /// Between `[` and `]`.
    pub internal_subset: Option<Span>,
}

/// `PUBLIC` has both IDs; `SYSTEM` only has `system_id`.
/// <https://www.w3.org/TR/xml/#NT-ExternalID>
#[derive(Clone, Copy, Debug)]
pub struct ExternalId {
    pub kind: ExternalIdKind,
    pub public_id: Option<Literal>,
    pub system_id: Literal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalIdKind {
    System,
    Public,
}

/// <https://www.w3.org/TR/xml/#NT-Reference>
#[derive(Clone, Copy, Debug)]
pub struct Reference {
    pub kind: ReferenceKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    /// `&name;`
    Entity,
    /// `&#10;`, `&#x1F;`
    Char,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<NodeId>() == 4);
    assert!(size_of::<Option<NodeId>>() == 4);
    assert!(size_of::<Span>() == 8);
    assert!(size_of::<Text>() == 12);
    assert!(size_of::<Comment>() == 8);
    assert!(size_of::<Cdata>() == 8);
    assert!(size_of::<ProcessingInstruction>() == 8);
    assert!(size_of::<Attribute>() == 24);
    assert!(size_of::<NodeKind>() == 16);
    assert!(size_of::<Node>() == 40);
    assert!(size_of::<Reference>() == 1);
};

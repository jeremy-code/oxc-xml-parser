//! AST node definitions.
//!
//! - Every node lives in one list ([`Root::nodes`]), linked by [`NodeId`]s to its parent, next sibling and children:
//!   a formatter walks up and down and keys its own tables by `NodeId`.
//! - No cooked values: names, attribute values and text are [`Span`]s into the original source.
//!   Entities are never decoded.
//! - Facts a printer would otherwise re-derive from the source
//!   (whitespace around text, how a tag was written) are fields; spans that follow from others are methods
//!   ([`Attribute::span`]).
//! - Formatter policy (whitespace sensitivity) stays out.

use std::num::NonZeroU32;

use oxc_allocator::{ArenaBox, ArenaVec};

use crate::span::Span;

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
    Document,
    Element(ArenaBox<'a, Element<'a>>),
    /// Character data between markup, never empty. Whitespace-only text is kept.
    Text(Text),
    Comment(Comment),
    DocType(DocType),
    Cdata,
    /// The end tag of an `html`, `head` or `body` whose start tag is omitted (`<title>t</title></head>`):
    /// HTML inserts the element around the content, which stays where it is; the end tag follows it.
    EndTag(ArenaBox<'a, EndTag>),
}

#[derive(Debug)]
pub struct Element<'a> {
    /// The tag name as written.
    pub name: Span,
    /// The name the tag table is keyed by: lowercased in HTML and Angular, as written in a Vue SFC;
    /// in Angular without its namespace prefix (`svg:rect` is `rect`).
    pub key: &'a str,
    /// In order, Angular's start-tag comments among them ([`AttributeKind::AngularComment`]).
    pub attributes: ArenaVec<'a, Attribute>,
    /// `<name …>`, including the `/>` when written; in a Vue SFC, a start tag a `</` ends has no `>` (`<C a="b"</C>`).
    pub start_tag: Span,
    /// The start tag ends with `/>`.
    /// In HTML this closes only void and foreign elements; elsewhere the `/` is ignored and the element has children.
    pub self_closing: bool,
    /// A void element: never has children or an end tag.
    pub void: bool,
    /// How the content between the tags was read.
    pub content: Content,
    /// HTML drops a line break right after the start tag (`pre` / `textarea` / `listing`, in the HTML namespace).
    pub ignores_first_lf: bool,
    /// That line break was there; it is not part of any child.
    pub leading_lf: bool,
    /// The end tag as written.
    /// `None` for void and self-closed elements, and for elements closed implicitly or by EOF.
    pub end_tag: Option<EndTag>,
}

#[derive(Clone, Copy, Debug)]
pub struct EndTag {
    /// `</name>`.
    pub span: Span,
    /// The name as written, which may differ in case from the start tag's; the `/` of htm's `<//>`.
    pub name: Span,
    /// What follows the name before the `>`, trimmed, which HTML ignores (`foo` of `</div foo>`).
    pub ignored: Option<Span>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Content {
    /// Markup.
    #[default]
    Normal,
    /// No markup until the end tag: `script`, `style`, a Vue SFC block.
    Raw,
    /// No markup until the end tag, but `{{ }}` still splits (Vue, Angular): `textarea`, `title`.
    Escapable,
}

#[derive(Debug)]
pub struct Attribute {
    pub name: Span,
    pub value: Option<AttributeValue>,
    pub kind: AttributeKind,
}

impl Attribute {
    /// From the name through the value's closing quote.
    pub fn span(&self) -> Span {
        let end = self
            .value
            .map_or(self.name.end, |value| value.span.end + u32::from(value.quote != Quote::None));
        Span::new(self.name.start, end)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AttributeValue {
    /// The value without its quotes.
    pub span: Span,
    pub quote: Quote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quote {
    None,
    Single,
    Double,
}

#[derive(Debug)]
pub enum AttributeKind {
    Plain,
}

#[derive(Clone, Copy, Debug)]
pub struct Text {
    /// The node's span without leading and trailing whitespace (HTML ASCII whitespace; NBSP is content).
    /// Empty (at the span's end) for whitespace-only text.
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
}

#[derive(Clone, Copy, Debug)]
pub struct Comment {
    /// Between `<!--` and `-->`, or the bogus comment's data.
    pub content: Span,
    /// `<!x>` / `<?x>`: not a real comment, printed verbatim.
    pub bogus: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct DocType {
    /// After `<!doctype`, trimmed (`html`).
    pub value: Span,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<Node<'static>>() == 40);
    assert!(size_of::<NodeKind<'static>>() == 16);
    assert!(size_of::<Element<'static>>() == 96);
    assert!(size_of::<Attribute>() == 20);
};

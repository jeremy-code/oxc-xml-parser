//! Parser entry point.
//!
//! One pass over the bytes builds the tree directly; there is no token stream.

mod doctype;
mod element;
mod error;
mod markup;
mod names;
mod text;

use memchr::memchr;
use oxc_allocator::{Allocator, ArenaVec};

use crate::{
    ast::{ContentKinds, Node, NodeId, NodeKind, Root},
    diagnostic::DiagnosticKind,
    span::{Span, span},
    utils::{is_whitespace_char, skip_whitespace},
};

use error::{PResult, bad_open, error};

pub struct Parser<'a> {
    allocator: &'a Allocator,
    source: &'a str,
}

impl<'a> Parser<'a> {
    pub fn new(allocator: &'a Allocator, source: &'a str) -> Self {
        Self { allocator, source }
    }

    /// A leading BOM is not handled here: callers strip it before parsing.
    ///
    /// # Errors
    ///
    /// The first broken structure (see [`DiagnosticKind`]); there is no recovery.
    pub fn parse(self) -> PResult<Root<'a>> {
        if u32::try_from(self.source.len()).is_err() {
            return error(DiagnosticKind::SourceTooLong, Span::empty(0));
        }
        // About one node per 16 bytes: the median of 994 real-world HTML and Angular templates (vscode, mdn-content, ecosystem-ci).
        // (TODO: remeasure on XML).
        let mut nodes = ArenaVec::with_capacity_in(self.source.len() / 16 + 1, &self.allocator);
        nodes.push(Node {
            kind: NodeKind::Document,
            span: span(0, self.source.len()),
            parent: None,
            next: None,
            first_child: None,
            last_child: None,
        });
        let mut builder = Builder::new(self.allocator, self.source, nodes);
        builder.run()?;
        Ok(Root { nodes: builder.nodes })
    }
}

/// An open element.
struct Frame {
    id: NodeId,
    name: Span,
    start_tag: Span,
    /// The kinds of child seen so far.
    kinds: ContentKinds,
}

struct Builder<'a> {
    allocator: &'a Allocator,
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    nodes: ArenaVec<'a, Node<'a>>,
    /// Open elements, outermost first.
    stack: Vec<Frame>,
    /// root has been read (closed or self-closing).
    root_seen: bool,
    /// DOCTYPE has been read.
    doctype_seen: bool,
}

impl<'a> Builder<'a> {
    fn new(allocator: &'a Allocator, source: &'a str, nodes: ArenaVec<'a, Node<'a>>) -> Self {
        Self {
            allocator,
            source,
            bytes: source.as_bytes(),
            pos: 0,
            stack: vec![],
            nodes,
            root_seen: false,
            doctype_seen: false,
        }
    }

    fn run(&mut self) -> PResult<()> {
        loop {
            if self.stack.is_empty() {
                if !self.document_level()? {
                    return Ok(());
                }
            } else {
                self.content()?;
            }
        }
    }

    /// One step outside the root element (`misc*`, root, `misc*`); `false` at the end of a complete document.
    fn document_level(&mut self) -> PResult<bool> {
        self.skip_ws();
        let at = self.pos;
        let Some(&byte) = self.bytes.get(at) else {
            if self.root_seen {
                return Ok(false);
            }
            return error(DiagnosticKind::MissingRoot, span(at, at));
        };
        if byte != b'<' {
            // Text, a reference or a BOM: up to the next `<`, minus trailing whitespace.
            let end = memchr(b'<', &self.bytes[at..]).map_or(self.bytes.len(), |i| at + i);
            let end =
                at + self.bytes[at..end].iter().rposition(|&b| !is_whitespace_char(b)).unwrap() + 1;
            return error(DiagnosticKind::UnexpectedText, span(at, end));
        }
        self.markup(false)?;
        Ok(true)
    }

    /// One step inside an element: text, a reference or markup.
    fn content(&mut self) -> PResult<()> {
        let at = self.pos;
        let Some(&byte) = self.bytes.get(at) else {
            let open = self.stack.last().unwrap();
            return error(DiagnosticKind::UnclosedElement, open.start_tag);
        };
        match byte {
            b'&' => self.reference(),
            b'<' => self.markup(true),
            _ => {
                self.text();
                Ok(())
            }
        }
    }

    /// A `<` construct: a tag, comment, processing instruction, declaration or CDATA.
    fn markup(&mut self, in_element: bool) -> PResult<()> {
        let at = self.pos;
        match self.bytes.get(at + 1) {
            None => error(DiagnosticKind::UnterminatedStartTag, span(at, at + 1)),
            Some(b'?') => self.processing_instruction_or_declaration(),
            Some(b'!') => self.declaration(in_element),
            Some(b'/') => self.end_tag(),
            Some(_) if self.name_starts_at(skip_whitespace(self.bytes, at + 1)) => self.start_tag(),
            Some(_) => bad_open(self.source, at),
        }
    }

    /// `<?`: a processing instruction, or the XML declaration (`<?xml` and whitespace), which only offset 0 may hold.
    fn processing_instruction_or_declaration(&mut self) -> PResult<()> {
        let at = self.pos;
        let rest = &self.bytes[at..];
        if rest.starts_with(b"<?xml") && rest.get(5).copied().is_some_and(is_whitespace_char) {
            if at == 0 {
                return self.xml_declaration();
            }
            return error(DiagnosticKind::MisplacedXmlDeclaration, span(at, at + 5));
        }
        self.processing_instruction()
    }

    /// Records a kind of child in the innermost open element.
    fn note(&mut self, kind: ContentKinds) {
        if let Some(frame) = self.stack.last_mut() {
            frame.kinds.insert(kind);
        }
    }

    /// Appends a node as the last child of the innermost open element (or the document).
    fn push(&mut self, kind: NodeKind<'a>, span: Span) -> NodeId {
        let id = NodeId::from_index(self.nodes.len());
        let parent = self.stack.last().map_or(NodeId::DOCUMENT, |frame| frame.id);
        let previous = self.nodes[parent.index()].last_child;
        self.nodes.push(Node {
            kind,
            span,
            parent: Some(parent),
            next: None,
            first_child: None,
            last_child: None,
        });
        match previous {
            Some(previous) => self.nodes[previous.index()].next = Some(id),
            None => self.nodes[parent.index()].first_child = Some(id),
        }
        self.nodes[parent.index()].last_child = Some(id);
        id
    }

    /// `<!`: a comment, a DOCTYPE, or (in an element) CDATA. Anything else is an error: a printer must not drop source.
    fn declaration(&mut self, in_element: bool) -> PResult<()> {
        let at = self.pos;
        let rest = &self.bytes[at..];
        if rest.starts_with(b"<!--") {
            self.comment()
        } else if rest.starts_with(b"<!DOCTYPE")
            && rest.get(9).is_none_or(|&b| is_whitespace_char(b))
        {
            if in_element || self.root_seen || self.doctype_seen {
                return error(DiagnosticKind::MisplacedDocType, span(at, at + 9));
            }
            self.doctype_seen = true;
            self.doctype()
        } else if in_element && rest.starts_with(b"<![CDATA[") {
            self.cdata()
        } else {
            error(DiagnosticKind::UnexpectedDeclaration, span(at, at + 2))
        }
    }

    // --- Scanning helpers

    #[inline]
    fn skip_ws(&mut self) -> bool {
        let before = self.pos;
        self.pos = skip_whitespace(self.bytes, before);
        self.pos > before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors() {
        for (source, kind, (start, end)) in [
            ("<a><!-- x", DiagnosticKind::UnterminatedComment, (3, 7)),
            ("<a><![CDATA[x", DiagnosticKind::UnterminatedCdata, (3, 12)),
            ("<a><?pi x", DiagnosticKind::UnterminatedProcessingInstruction, (3, 7)),
            ("<a><?pi", DiagnosticKind::UnterminatedProcessingInstruction, (3, 7)),
            ("<a b=\"1\"", DiagnosticKind::UnterminatedStartTag, (0, 2)),
            ("<a><", DiagnosticKind::UnterminatedStartTag, (3, 4)),
            ("<a></a", DiagnosticKind::UnterminatedEndTag, (3, 6)),
            ("<a></", DiagnosticKind::UnterminatedEndTag, (3, 5)),
            ("<a b=\"1>", DiagnosticKind::UnterminatedAttributeValue, (5, 6)),
            ("<a><b>", DiagnosticKind::UnclosedElement, (3, 6)),
            ("<a>x&amp;", DiagnosticKind::UnclosedElement, (0, 3)),
            ("</a>", DiagnosticKind::UnexpectedEndTag, (0, 4)),
            ("<a/></a >", DiagnosticKind::UnexpectedEndTag, (4, 9)),
            ("<a></b>", DiagnosticKind::MismatchedEndTag, (5, 6)),
            ("< /a>", DiagnosticKind::InvalidName, (2, 3)),
            ("<a>< /a>", DiagnosticKind::InvalidName, (5, 6)),
            ("<a></ >", DiagnosticKind::InvalidName, (6, 7)),
            ("<a>< ", DiagnosticKind::UnterminatedStartTag, (3, 4)),
            ("<a $/>", DiagnosticKind::InvalidName, (3, 4)),
            ("<a></a $>", DiagnosticKind::InvalidName, (7, 8)),
            ("<a><?1?></a>", DiagnosticKind::InvalidName, (5, 6)),
            ("<a b/>", DiagnosticKind::InvalidAttribute, (3, 4)),
            ("<a b=1/>", DiagnosticKind::InvalidAttribute, (3, 5)),
            ("<a b=\"1\"c=\"2\"/>", DiagnosticKind::InvalidAttribute, (8, 9)),
            ("<a b=\"<\"/>", DiagnosticKind::InvalidAttribute, (3, 6)),
            ("<a /x>", DiagnosticKind::InvalidAttribute, (3, 4)),
            ("<a>&</a>", DiagnosticKind::InvalidReference, (3, 4)),
            ("<a>&x</a>", DiagnosticKind::InvalidReference, (3, 4)),
            ("<a>&#;</a>", DiagnosticKind::InvalidReference, (3, 4)),
            ("<a>&#x;</a>", DiagnosticKind::InvalidReference, (3, 4)),
            ("x<a/>", DiagnosticKind::UnexpectedText, (0, 1)),
            ("<a/>x y \n", DiagnosticKind::UnexpectedText, (4, 7)),
            ("\u{feff}<a/>", DiagnosticKind::UnexpectedText, (0, 3)),
            ("<a/><?xml version=\"1.0\"?>", DiagnosticKind::MisplacedXmlDeclaration, (4, 9)),
            ("<a><?xml\tx?></a>", DiagnosticKind::MisplacedXmlDeclaration, (3, 8)),
            (" <?xml version=\"1.0\"?><a/>", DiagnosticKind::MisplacedXmlDeclaration, (1, 6)),
            ("<!ELEMENT a>", DiagnosticKind::UnexpectedDeclaration, (0, 2)),
            ("<a><!ELEMENT a></a>", DiagnosticKind::UnexpectedDeclaration, (3, 5)),
            ("<![CDATA[x]]><a/>", DiagnosticKind::UnexpectedDeclaration, (0, 2)),
            ("", DiagnosticKind::MissingRoot, (0, 0)),
            ("  <!-- c -->\n", DiagnosticKind::MissingRoot, (13, 13)),
            ("<!DOCTYPE", DiagnosticKind::UnterminatedDocType, (0, 9)),
            ("<!DOCTYPE a", DiagnosticKind::UnterminatedDocType, (0, 9)),
            ("<!DOCTYPE a SYSTEM \"x", DiagnosticKind::UnterminatedDocType, (0, 9)),
            ("<!DOCTYPE a [ <!-- ]", DiagnosticKind::UnterminatedDocType, (0, 9)),
            ("<!DOCTYPE a [ \"]", DiagnosticKind::UnterminatedDocType, (0, 9)),
            ("<!DOCTYPE a [ ] ", DiagnosticKind::UnterminatedDocType, (0, 9)),
            ("<a/><!DOCTYPE a>", DiagnosticKind::MisplacedDocType, (4, 13)),
            ("<!DOCTYPE a><!DOCTYPE b><a/>", DiagnosticKind::MisplacedDocType, (12, 21)),
            ("<a><!DOCTYPE a></a>", DiagnosticKind::MisplacedDocType, (3, 12)),
            ("<!DOCTYPE a b><a/>", DiagnosticKind::InvalidDocType, (12, 13)),
            ("<!DOCTYPE a SYSTEM x><a/>", DiagnosticKind::InvalidDocType, (19, 20)),
            ("<!DOCTYPE a PUBLIC \"p\"><a/>", DiagnosticKind::InvalidDocType, (22, 23)),
            ("<!DOCTYPE >", DiagnosticKind::InvalidName, (10, 11)),
            ("<!DOCTYPEx a><a/>", DiagnosticKind::UnexpectedDeclaration, (0, 2)),
            ("<?xml version=\"1.0\"", DiagnosticKind::UnterminatedProcessingInstruction, (0, 5)),
            ("<?xml ?", DiagnosticKind::UnterminatedProcessingInstruction, (0, 5)),
            ("<?xml version?><a/>", DiagnosticKind::InvalidAttribute, (6, 13)),
            ("<?xml version=\"1.0\" $?><a/>", DiagnosticKind::InvalidName, (20, 21)),
            ("<a/><b/>", DiagnosticKind::MultipleRoots, (4, 8)),
            ("<a></a> <b c=\"d\">", DiagnosticKind::MultipleRoots, (8, 17)),
        ] {
            let allocator = Allocator::default();
            let diagnostic = Parser::new(&allocator, source).parse().unwrap_err();
            assert_eq!(
                (diagnostic.kind, diagnostic.span),
                (kind, Span::new(start, end)),
                "{source:?}"
            );
            assert!(diagnostic.span.end as usize <= source.len(), "{source:?}");
        }
    }
}

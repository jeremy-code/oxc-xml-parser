//! Parser entry point.
//!
//! One pass over the bytes builds the tree directly; there is no token stream.
//! Tree construction is limited to the tag table (`tags.rs`):
//! void elements, raw text, implicit closing, what `head` holds.

mod error;

use oxc_allocator::{Allocator, ArenaVec};

use crate::{
    ast::{ContentKinds, Node, NodeId, NodeKind, Root},
    diagnostic::{Diagnostic, DiagnosticKind},
    span::{Span, span},
    utils::{is_whitespace_char, skip_whitespace},
};
use memchr::memchr;

use error::{PResult, error};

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
            return Err(Diagnostic::new(DiagnosticKind::SourceTooLong, Span::empty(0)));
        }
        // About one node per 16 bytes: the median of 994 real-world HTML and Angular templates (vscode, mdn-content, ecosystem-ci).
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
    /// The kinds of childdren seen so far
    kinds: ContentKinds,
}

struct Builder<'a> {
    allocator: &'a Allocator,
    source: &'a str,
    /// The source up to where the current parse stops.
    bytes: &'a [u8],
    pos: usize,
    stack: Vec<Frame>,
    nodes: ArenaVec<'a, Node<'a>>,
    /// root has been read (closed or self-closing).
    root_seen: bool,
    /// DOCTYPE has been read
    doctype_seen: bool,
}

impl<'a> Builder<'a> {
    /// `nodes` holds the document node.
    fn new(allocator: &'a Allocator, source: &'a str, nodes: ArenaVec<'a, Node<'a>>) -> Self {
        Self {
            allocator,
            source,
            bytes: source.as_bytes(),
            pos: 0,
            stack: Vec::new(),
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
                return error(DiagnosticKind::MismatchedEndTag, span(69, 69));
            }
        }
    }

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
        Ok(true)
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
            ("", DiagnosticKind::MissingRoot, (0, 0)),
            ("x<a/>", DiagnosticKind::UnexpectedText, (0, 1)),
            (" x", DiagnosticKind::UnexpectedText, (1, 2)),
            ("<a/>x y \n", DiagnosticKind::UnexpectedText, (4, 7)),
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

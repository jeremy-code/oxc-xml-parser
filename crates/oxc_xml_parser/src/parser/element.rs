//! Start tags, attributes and end tags.

use oxc_allocator::{ArenaBox, ArenaVec};

use crate::{
    ast::{ContentKinds, Element, EndTag, NodeKind},
    diagnostic::{Diagnostic, DiagnosticKind},
    span::span,
    utils::skip_whitespace,
};

use super::{
    Builder, Frame,
    error::{PResult, error, unexpected_char},
};

impl Builder<'_> {
    /// A start tag; opens the element unless self-closing.
    pub(super) fn start_tag(&mut self) -> PResult<()> {
        let start = self.pos;
        // Whitespace after `<` is accepted (DIVERGENCES.md).
        self.pos = skip_whitespace(self.bytes, start + 1);
        let name = self.read_name();
        let unterminated = Diagnostic::new(
            DiagnosticKind::UnterminatedStartTag,
            span(start, name.span.end as usize),
        );
        let attributes = ArenaVec::new_in(&self.allocator);
        let self_closing = loop {
            match self.bytes.get(self.pos) {
                None => return Err(unterminated),
                Some(b'>') => {
                    self.pos += 1;
                    break false;
                }
                Some(b'/') => match self.bytes.get(self.pos + 1) {
                    Some(b'>') => {
                        self.pos += 2;
                        break true;
                    }
                    Some(_) => {
                        return error(
                            DiagnosticKind::InvalidAttribute,
                            span(self.pos, self.pos + 1),
                        );
                    }
                    None => return Err(unterminated),
                },
                Some(_) => {
                    return error(DiagnosticKind::InvalidAttribute, span(self.pos, self.pos + 1));
                }
            }
        };
        let start_tag = span(start, self.pos);
        if self.stack.is_empty() && self.root_seen {
            return error(DiagnosticKind::MultipleRoots, start_tag);
        }
        self.note(ContentKinds::ELEMENT);
        let element = Element {
            name,
            attributes,
            start_tag,
            self_closing,
            end_tag: None,
            kinds: ContentKinds::empty(),
        };
        let id =
            self.push(NodeKind::Element(ArenaBox::new_in(element, &self.allocator)), start_tag);
        if self_closing {
            self.root_seen |= self.stack.is_empty();
        } else {
            self.stack.push(Frame { id, name: name.span, start_tag, kinds: ContentKinds::empty() });
        }
        Ok(())
    }

    /// `</name>`; closes the open element.
    pub(super) fn end_tag(&mut self) -> PResult<()> {
        let start = self.pos;
        self.pos = skip_whitespace(self.bytes, start + 2);
        if self.pos >= self.bytes.len() {
            return error(DiagnosticKind::UnterminatedEndTag, span(start, start + 2));
        }
        let name = self.expect_name()?.span;
        self.skip_ws();
        match self.bytes.get(self.pos) {
            Some(b'>') => {}
            None => {
                return error(DiagnosticKind::UnterminatedEndTag, span(start, name.end as usize));
            }
            // Neither a name nor `>`.
            Some(_) => return unexpected_char(self.source, self.pos, DiagnosticKind::InvalidName),
        }
        self.pos += 1;
        let tag = span(start, self.pos);
        let Some(frame) = self.stack.last() else {
            return error(DiagnosticKind::UnexpectedEndTag, tag);
        };
        if frame.name.slice(self.source) != name.slice(self.source) {
            return error(DiagnosticKind::MismatchedEndTag, name);
        }
        let frame = self.stack.pop().unwrap();
        let node = &mut self.nodes[frame.id.index()];
        node.span.end = tag.end;
        if let NodeKind::Element(element) = &mut node.kind {
            element.end_tag = Some(EndTag { span: tag, name });
            element.kinds = frame.kinds;
        }
        if self.stack.is_empty() {
            self.root_seen = true;
        }
        Ok(())
    }
}

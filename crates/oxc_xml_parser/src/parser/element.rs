//! Start tags, attributes and end tags.

use oxc_allocator::{ArenaBox, ArenaVec};

use crate::{
    ast::{Attribute, ContentKinds, Element, EndTag, Literal, NodeKind, Quote},
    diagnostic::{Diagnostic, DiagnosticKind},
    span::span,
};

use super::{
    Builder, Open,
    error::{PResult, error, unexpected_char},
};

impl Builder<'_> {
    /// `</name>`; closes the open element.
    pub(super) fn end_tag(&mut self) -> PResult<()> {
        let start = self.pos;
        self.pos = self.skip_ws(start + 2);
        if self.pos >= self.bytes.len() {
            return error(DiagnosticKind::UnterminatedEndTag, span(start, start + 2));
        }
        let name = self.expect_name()?.span;
        self.pos = self.skip_ws(self.pos);
        match self.byte(self.pos) {
            Some(b'>') => {}
            None => {
                return error(DiagnosticKind::UnterminatedEndTag, span(start, name.end as usize));
            }
            // Neither a name nor `>`.
            Some(_) => return unexpected_char(self.source, self.pos, DiagnosticKind::InvalidName),
        }
        self.pos += 1;
        let tag = span(start, self.pos);
        let Some(open) = self.stack.last() else {
            return error(DiagnosticKind::UnexpectedEndTag, tag);
        };
        if open.name.slice(self.source) != name.slice(self.source) {
            return error(DiagnosticKind::MismatchedEndTag, name);
        }
        let open = self.stack.pop().unwrap();
        let node = &mut self.nodes[open.id.index()];
        node.span.end = tag.end;
        if let NodeKind::Element(element) = &mut node.kind {
            element.end_tag = Some(EndTag { span: tag, name });
            element.kinds = open.kinds;
        }
        if self.stack.is_empty() {
            self.root_seen = true;
        }
        Ok(())
    }

    /// A start tag; opens the element unless self-closing.
    pub(super) fn start_tag(&mut self) -> PResult<()> {
        let start = self.pos;
        self.pos = self.skip_ws(start + 1);
        let name = self.read_name();
        let unterminated = Diagnostic::new(
            DiagnosticKind::UnterminatedStartTag,
            span(start, name.span.end as usize),
        );
        let mut attributes = ArenaVec::new_in(&self.allocator);
        let is_self_closing = loop {
            let at = self.pos;
            self.pos = self.skip_ws(at);

            match self.byte(self.pos) {
                None => return Err(unterminated),
                Some(b'>') => {
                    self.pos += 1;
                    break false;
                }
                Some(b'/') => match self.byte(self.pos + 1) {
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
                // Non-whitespace text beside start tag name must be an attribute
                Some(_) => attributes.push(self.attribute(self.pos > at, unterminated)?),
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
            self_closing: is_self_closing,
            end_tag: None,
            kinds: ContentKinds::empty(),
        };
        let id =
            self.push(NodeKind::Element(ArenaBox::new_in(element, &self.allocator)), start_tag);
        if is_self_closing {
            self.root_seen |= self.stack.is_empty();
        } else {
            self.stack.push(Open { id, name: name.span, start_tag, kinds: ContentKinds::empty() });
        }
        Ok(())
    }

    /// `name="value"`. `is_separated`: whitespace came before it. `unterminated`: the error at end of input.
    pub(super) fn attribute(
        &mut self,
        is_separated: bool,
        unterminated: Diagnostic,
    ) -> PResult<Attribute> {
        let start = self.pos;
        let name = self.expect_name()?;
        if !is_separated {
            return error(DiagnosticKind::InvalidAttribute, name.span);
        }
        self.pos = self.skip_ws(self.pos);
        match self.byte(self.pos) {
            None => return Err(unterminated),
            Some(b'=') => {}
            Some(_) => {
                return error(
                    DiagnosticKind::InvalidAttribute,
                    span(start, name.span.end as usize),
                );
            }
        }
        self.pos = self.skip_ws(self.pos + 1);
        let Some(byte) = self.byte(self.pos) else { return Err(unterminated) };
        let Some(quote) = Quote::from_byte(byte) else {
            return error(DiagnosticKind::InvalidAttribute, span(start, self.pos));
        };
        let open = self.pos;
        let Some(value) = self.literal(quote) else {
            return error(DiagnosticKind::UnterminatedAttributeValue, span(open, open + 1));
        };
        if let Some(lt) = self.find(value.span.start as usize, value.span.end as usize, b"<") {
            return error(DiagnosticKind::InvalidAttribute, span(start, lt));
        }
        Ok(Attribute { name, value })
    }

    /// The value after the opening `quote` here (no escapes); `None` when the closing one is missing.
    pub(super) fn literal(&mut self, quote: Quote) -> Option<Literal> {
        let start = self.pos + 1;
        let end = self.find(start, self.bytes.len(), &[quote.as_byte()])?;
        self.pos = end + 1;
        Some(Literal { span: span(start, end), quote })
    }
}

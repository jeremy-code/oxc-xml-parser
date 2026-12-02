//! Start tags, attributes and end tags.

use oxc_allocator::{ArenaBox, ArenaVec};

use crate::{
    ast::{Attribute, ContentKinds, Element, EndTag, NodeKind, Quote, Quoted},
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
        let mut attributes = ArenaVec::new_in(&self.allocator);
        let self_closing = loop {
            let separated = self.skip_ws();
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
                Some(_) => attributes.push(self.attribute(separated, unterminated)?),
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

    /// `name="value"`. `separated`: whitespace came before it. `unterminated`: the error at end of input.
    pub(super) fn attribute(
        &mut self,
        separated: bool,
        unterminated: Diagnostic,
    ) -> PResult<Attribute> {
        let start = self.pos;
        let name = self.expect_name()?;
        if !separated {
            return error(DiagnosticKind::InvalidAttribute, name.span);
        }
        self.skip_ws();
        match self.bytes.get(self.pos) {
            None => return Err(unterminated),
            Some(b'=') => {}
            Some(_) => {
                return error(
                    DiagnosticKind::InvalidAttribute,
                    span(start, name.span.end as usize),
                );
            }
        }
        self.pos += 1;
        self.skip_ws();
        let quote = match self.bytes.get(self.pos) {
            None => return Err(unterminated.clone()),
            Some(b'"') => Quote::Double,
            Some(b'\'') => Quote::Single,
            Some(_) => {
                return Err(Diagnostic::new(
                    DiagnosticKind::InvalidAttribute,
                    span(self.pos, self.pos),
                ));
            }
        };
        let open = self.pos;
        let value_start = open + 1;
        let quote_byte = if quote == Quote::Double { b'"' } else { b'\'' };
        let Some(close) =
            memchr::memchr(quote_byte, &self.bytes[value_start..]).map(|i| value_start + i)
        else {
            return Err(Diagnostic::new(
                DiagnosticKind::UnterminatedAttributeValue,
                span(open, value_start),
            ));
        };
        if let Some(lt) = memchr::memchr(b'<', &self.bytes[value_start..close]) {
            return Err(Diagnostic::new(
                DiagnosticKind::InvalidAttribute,
                span(value_start, value_start + lt),
            ));
        }
        self.pos = close + 1;
        Ok(Attribute { name, value: Quoted { span: span(value_start, close), quote } })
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

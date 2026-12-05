//! Comments, CDATA, processing instructions and the XML declaration.

use oxc_allocator::{ArenaBox, ArenaVec};

use crate::{
    Diagnostic, Span,
    ast::{Cdata, Comment, ContentKinds, NodeKind, ProcessingInstruction, XmlDeclaration},
    diagnostic::DiagnosticKind,
    parser::error::unexpected_char,
    span::span,
    utils::is_whitespace_char,
};

use super::{
    Builder,
    error::{PResult, error},
};

impl Builder<'_> {
    /// Starts with `<`: a processing instruction, XML declaration, tag,
    /// comment, doctype, or CDATA. <https://www.w3.org/TR/xml/#dt-markup>
    pub(super) fn markup(&mut self, in_element: bool) -> PResult<()> {
        let start = self.pos;
        match self.byte(start + 1) {
            None => error(DiagnosticKind::UnterminatedStartTag, span(start, start + 1)),
            Some(b'?') => self.processing_instruction_or_xml_declaration(),
            // CDATA is format `<!` but MUST be inside an element
            Some(b'!') => self.declaration(in_element),
            Some(b'/') => self.end_tag(),
            Some(_) => match self.skip_ws(start + 1) {
                next if self.name_starts_at(next) => self.start_tag(),
                next if next < self.bytes.len() => {
                    unexpected_char(self.source, next, DiagnosticKind::InvalidName)
                }
                _ => error(DiagnosticKind::UnterminatedStartTag, span(start, start + 1)),
            },
        }
    }

    /// `<?`: a processing instruction or XML declaration.
    fn processing_instruction_or_xml_declaration(&mut self) -> PResult<()> {
        let at = self.pos;
        let rest = &self.bytes[at..];
        if rest.starts_with(b"<?xml") && self.byte(at + 5).is_some_and(is_whitespace_char) {
            if at == 0 {
                return self.xml_declaration();
            }
            return error(DiagnosticKind::MisplacedXmlDeclaration, span(at, at + 5));
        }
        self.processing_instruction()
    }

    /// Starts with `<!`; a comment, a DOCTYPE, or (in an element) CDATA. Not
    /// equivalent to XML's definition of [markup
    /// declaration](https://www.w3.org/TR/xml/#dt-markupdecl), which excludes
    /// Doctype and CData and includes processing instructions.
    fn declaration(&mut self, in_element: bool) -> PResult<()> {
        let at = self.pos;
        let rest = &self.bytes[at..];
        if rest.starts_with(b"<!--") {
            self.comment()
        } else if rest.starts_with(b"<!DOCTYPE")
            && rest.get(9).is_none_or(|&b| is_whitespace_char(b))
        // Per https://www.w3.org/TR/xml/#NT-doctypedecl, must be followed by whitespace
        {
            // Must appear before root and be in prolog
            // https://www.w3.org/TR/xml/#NT-prolog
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

    /// `<?xml version="1.0" ...?>`.
    pub(super) fn xml_declaration(&mut self) -> PResult<()> {
        let start = self.pos;
        self.pos += 5;
        let unterminated = Diagnostic::new(
            DiagnosticKind::UnterminatedProcessingInstruction,
            span(start, start + 5),
        );
        let mut attributes = ArenaVec::new_in(&self.allocator);
        loop {
            let at = self.pos;
            self.pos = self.skip_ws(at);
            let rest = &self.bytes[self.pos..];
            if rest.starts_with(b"?>") {
                self.pos += 2;
                break;
            }
            if rest.is_empty() || rest == b"?" {
                return Err(unterminated);
            }
            attributes.push(self.attribute(self.pos > at, unterminated)?);
        }
        let declaration = XmlDeclaration { attributes };
        let kind = NodeKind::XmlDeclaration(ArenaBox::new_in(declaration, &self.allocator));
        self.push(kind, span(start, self.pos));
        Ok(())
    }

    /// `<?target data?>`; the data may span lines.
    pub(super) fn processing_instruction(&mut self) -> PResult<()> {
        let start = self.pos;
        self.pos = start + 2;
        let target_end = self.expect_name()?.span.end as usize;
        let Some(end) = self.find(target_end, self.bytes.len(), b"?>") else {
            return error(
                DiagnosticKind::UnterminatedProcessingInstruction,
                span(start, target_end),
            );
        };
        let data_start = self.skip_ws(target_end);
        self.pos = end + 2;
        self.note(ContentKinds::PI);
        self.push(
            #[expect(clippy::cast_possible_truncation)]
            NodeKind::ProcessingInstruction(ProcessingInstruction {
                target_end: target_end as u32,
                data_start: data_start as u32,
            }),
            span(start, self.pos),
        );
        Ok(())
    }

    /// `<!-- ... -->`.
    ///
    /// Unlike actual XML, This does not check for whitespace immediately
    /// preceiding '-->' (i.e. '--->' is not allowed).
    pub(super) fn comment(&mut self) -> PResult<()> {
        let (content, span) = self.markup_until(4, b"-->", DiagnosticKind::UnterminatedComment)?;
        self.note(ContentKinds::COMMENT);
        self.push(NodeKind::Comment(Comment { content }), span);
        Ok(())
    }

    /// `<![CDATA[ ... ]]>`.
    pub(super) fn cdata(&mut self) -> PResult<()> {
        let (content, span) = self.markup_until(9, b"]]>", DiagnosticKind::UnterminatedCdata)?;
        self.note(ContentKinds::CDATA);
        self.push(NodeKind::Cdata(Cdata { content }), span);
        Ok(())
    }

    // --- Helpers

    /// `open` bytes, then content up to `close`; returns the span
    /// correspondings to the inner part and the whole node. `unterminated` is
    /// reported on the opening when `close` is missing.
    fn markup_until(
        &mut self,
        open: usize,
        close: &[u8],
        unterminated: DiagnosticKind,
    ) -> PResult<(Span, Span)> {
        let start = self.pos;
        let content_start = start + open;
        let Some(end) = self.find(content_start, self.bytes.len(), close) else {
            return error(unterminated, span(start, content_start));
        };
        self.pos = end + close.len();
        Ok((span(content_start, end), span(start, self.pos)))
    }
}

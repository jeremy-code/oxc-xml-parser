use memchr::memmem;
use oxc_allocator::{ArenaBox, ArenaVec};

use crate::{
    Diagnostic,
    ast::{ContentKinds, NodeKind, ProcessingInstruction, XmlDeclaration},
    diagnostic::DiagnosticKind,
    parser::error::bad_open,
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
    pub(super) fn markup(&mut self) -> PResult<()> {
        let start = self.pos;
        match self.byte(start + 1) {
            None => error(DiagnosticKind::UnterminatedStartTag, span(start, start + 1)),
            Some(b'?') => self.processing_instruction_or_xml_declaration(),
            Some(b'/') => self.end_tag(),
            Some(_) if self.name_starts_at(self.skip_ws(start + 1)) => self.start_tag(),
            Some(_) => bad_open(self.source, start),
        }
    }

    /// `<?`: a processing instruction or XML declaration.
    fn processing_instruction_or_xml_declaration(&mut self) -> PResult<()> {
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
        let Some(end) = memmem::find(&self.bytes[target_end..], b"?>").map(|i| target_end + i)
        else {
            return error(
                DiagnosticKind::UnterminatedProcessingInstruction,
                span(start, target_end),
            );
        };
        let data_start = self.skip_ws(target_end);
        self.pos = end + 2;
        self.note(ContentKinds::PI);
        #[expect(clippy::cast_possible_truncation)]
        let pi =
            ProcessingInstruction { target_end: target_end as u32, data_start: data_start as u32 };
        self.push(NodeKind::ProcessingInstruction(pi), span(start, self.pos));
        Ok(())
    }
}

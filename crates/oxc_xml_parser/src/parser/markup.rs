//! Comments, CDATA, processing instructions and the XML declaration (whose pseudo-attributes are `Attribute`s).

use memchr::memmem;
use oxc_allocator::{ArenaBox, ArenaVec};

use crate::{
    ast::{ContentKinds, NodeKind, ProcessingInstruction, XmlDeclaration},
    diagnostic::{Diagnostic, DiagnosticKind},
    span::span,
    utils::is_whitespace_char,
};

use super::{
    Builder,
    error::{PResult, error},
};

impl Builder<'_> {
    /// `<?target data?>`; the data may span lines.
    pub(super) fn processing_instruction(&mut self) -> PResult<()> {
        let start = self.pos;
        self.pos = start + 2;
        let target_end = self.expect_name()?.span.end as usize;
        // The target ends at the first non-name character and the rest is data up to `?>`,
        let Some(end) = memmem::find(&self.bytes[target_end..], b"?>").map(|i| target_end + i)
        else {
            return error(
                DiagnosticKind::UnterminatedProcessingInstruction,
                span(start, target_end),
            );
        };
        let data_start = target_end
            + self.bytes[target_end..end].iter().take_while(|&&b| is_whitespace_char(b)).count();
        self.pos = end + 2;
        self.note(ContentKinds::PI);
        #[expect(clippy::cast_possible_truncation)]
        let pi =
            ProcessingInstruction { target_end: target_end as u32, data_start: data_start as u32 };
        self.push(NodeKind::ProcessingInstruction(pi), span(start, self.pos));
        Ok(())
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
            let separated = self.skip_ws();
            let rest = &self.bytes[self.pos..];
            if rest.starts_with(b"?>") {
                self.pos += 2;
                break;
            }
            if rest.is_empty() || rest == b"?" {
                return Err(unterminated);
            }
            attributes.push(self.attribute(separated, unterminated)?);
        }
        let declaration = XmlDeclaration { attributes };
        let kind = NodeKind::XmlDeclaration(ArenaBox::new_in(declaration, &self.allocator));
        self.push(kind, span(start, self.pos));
        Ok(())
    }
}

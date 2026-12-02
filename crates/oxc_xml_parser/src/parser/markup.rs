//! Comments, CDATA, processing instructions and the XML declaration (whose pseudo-attributes are `Attribute`s).

use memchr::memmem;
use oxc_allocator::{ArenaBox, ArenaVec};

use crate::{
    ast::{Cdata, Comment, ContentKinds, NodeKind, ProcessingInstruction, XmlDeclaration},
    diagnostic::{Diagnostic, DiagnosticKind},
    parser::bad_open,
    span::{Span, span},
    utils::{is_whitespace_char, skip_whitespace},
};

use super::{
    Builder,
    error::{PResult, error},
};

impl Builder<'_> {
    /// A `<` construct: a tag, comment, processing instruction, declaration or CDATA.
    pub(super) fn markup(&mut self, in_element: bool) -> PResult<()> {
        let start = self.pos;
        match self.bytes.get(start + 1) {
            None => error(DiagnosticKind::UnterminatedStartTag, span(start, start + 1)),
            Some(b'?') => self.processing_instruction_or_declaration(),
            Some(b'!') => self.declaration(in_element),
            Some(b'/') => self.end_tag(),
            Some(_) if self.name_starts_at(skip_whitespace(self.bytes, start + 1)) => {
                self.start_tag()
            }
            Some(_) => bad_open(self.source, start),
        }
    }

    /// `<!-- ... -->`.
    pub(super) fn comment(&mut self) -> PResult<()> {
        let (content, whole) = self.until(4, b"-->", DiagnosticKind::UnterminatedComment)?;
        self.note(ContentKinds::COMMENT);
        self.push(NodeKind::Comment(Comment { content }), whole);
        Ok(())
    }

    /// `<![CDATA[ ... ]]>`.
    pub(super) fn cdata(&mut self) -> PResult<()> {
        let (content, whole) = self.until(9, b"]]>", DiagnosticKind::UnterminatedCdata)?;
        self.note(ContentKinds::CDATA);
        self.push(NodeKind::Cdata(Cdata { content }), whole);
        Ok(())
    }

    /// `open` bytes, then content up to `close`; returns the content and the whole construct.
    /// `unterminated` is reported on the opening when `close` is missing.
    fn until(
        &mut self,
        open: usize,
        close: &[u8],
        unterminated: DiagnosticKind,
    ) -> PResult<(Span, Span)> {
        let start = self.pos;
        let content_start = start + open;
        let Some(end) =
            memmem::find(&self.bytes[content_start..], close).map(|i| content_start + i)
        else {
            return error(unterminated, span(start, content_start));
        };
        self.pos = end + close.len();
        Ok((span(content_start, end), span(start, self.pos)))
    }

    /// `<?target data?>`; the data may span lines.
    pub(super) fn processing_instruction(&mut self) -> PResult<()> {
        let start = self.pos;
        self.pos = start + 2;
        let target_end = self.expect_name()?.span.end as usize;
        // As in the oracle, the target ends at the first non-name character and the rest is data up to `?>`,
        // even without separating whitespace (DIVERGENCES.md).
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

    /// `<!`: a comment, a DOCTYPE, or (in an element) CDATA.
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
}

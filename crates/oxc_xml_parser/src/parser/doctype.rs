//! `<!DOCTYPE name`, optionally `SYSTEM "x"` or `PUBLIC "x" "y"`, optionally `[ ... ]`, then `>`.
//!
//! The internal subset is one opaque span. Finding its `]` skips literals, comments and processing instructions.

use memchr::memmem;
use oxc_allocator::ArenaBox;

use crate::{
    ast::{DocType, ExternalId, ExternalIdKind, Literal, NodeKind, Quote},
    diagnostic::{Diagnostic, DiagnosticKind},
    span::span,
};

use super::{
    Builder,
    error::{PResult, unexpected_char},
};

impl Builder<'_> {
    /// `<!DOCTYPE`, followed by whitespace or the end of input.
    pub(super) fn doctype(&mut self) -> PResult<()> {
        let start = self.pos;
        let unterminated =
            Diagnostic::new(DiagnosticKind::UnterminatedDocType, span(start, start + 9));
        self.pos = self.skip_ws(self.pos + 9);
        if self.pos >= self.bytes.len() {
            return Err(unterminated);
        }
        let name = self.expect_name()?.span;
        self.pos = self.skip_ws(self.pos);

        let external_id = if self.keyword(b"SYSTEM") {
            self.doctype_required_ws(unterminated)?;
            let system_id = self.doctype_literal(unterminated)?;
            Some(ExternalId { kind: ExternalIdKind::System, public_id: None, system_id })
        } else if self.keyword(b"PUBLIC") {
            self.doctype_required_ws(unterminated)?;
            let public_id = self.doctype_literal(unterminated)?;
            self.doctype_required_ws(unterminated)?;
            let system_id = self.doctype_literal(unterminated)?;
            Some(ExternalId { kind: ExternalIdKind::Public, public_id: Some(public_id), system_id })
        } else {
            None
        };
        self.pos = self.skip_ws(self.pos);

        let internal_subset = if self.byte(self.pos) == Some(b'[') {
            let open = self.pos + 1;
            let close = self.scan_subset(open).ok_or(unterminated)?;
            self.pos = self.skip_ws(close + 1);
            Some(span(open, close))
        } else {
            None
        };

        if self.byte(self.pos) != Some(b'>') {
            return doctype_stop(self.source, self.pos, unterminated);
        }
        self.pos += 1;
        let doctype = DocType { name, external_id, internal_subset };
        let kind = NodeKind::DocType(ArenaBox::new_in(doctype, &self.allocator));
        self.push(kind, span(start, self.pos));
        Ok(())
    }

    /// Skips `word` if it is here.
    fn keyword(&mut self, word: &[u8]) -> bool {
        let found = self.bytes[self.pos..].starts_with(word);
        if found {
            self.pos += word.len();
        }
        found
    }

    /// Skips at least one whitespace byte.
    fn doctype_required_ws(&mut self, unterminated: Diagnostic) -> PResult<()> {
        let at = self.pos;
        self.pos = self.skip_ws(at);
        if self.pos > at { Ok(()) } else { doctype_stop(self.source, self.pos, unterminated) }
    }

    /// A quoted literal, without the whitespace after it.
    fn doctype_literal(&mut self, unterminated: Diagnostic) -> PResult<Literal> {
        let quote = self.byte(self.pos).and_then(Quote::from_byte);
        let Some(quote) = quote else {
            return doctype_stop(self.source, self.pos, unterminated);
        };
        self.literal(quote).ok_or(unterminated)
    }

    /// The offset of the `]` closing the subset that opened before `from`; `None` at end of input.
    fn scan_subset(&self, from: usize) -> Option<usize> {
        let mut at = from;
        loop {
            let rest = &self.bytes[at..];
            // How far to move past a literal, comment or processing instruction.
            let skip = |open: &[u8], close: &[u8]| {
                memmem::find(&rest[open.len()..], close).map(|i| open.len() + i + close.len())
            };
            at += match rest.first()? {
                b']' => return Some(at),
                b'"' => skip(b"\"", b"\"")?,
                b'\'' => skip(b"'", b"'")?,
                b'<' if rest.starts_with(b"<!--") => skip(b"<!--", b"-->")?,
                b'<' if rest.starts_with(b"<?") => skip(b"<?", b"?>")?,
                _ => 1,
            };
        }
    }
}

/// A doctype that fails at `at`: `unterminated` at end of input, else `InvalidDocType` on that character.
fn doctype_stop<T>(source: &str, at: usize, unterminated: Diagnostic) -> PResult<T> {
    if at >= source.len() {
        return Err(unterminated);
    }
    unexpected_char(source, at, DiagnosticKind::InvalidDocType)
}

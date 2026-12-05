//! Names: XML 1.0 (Fifth Edition) `NameStartChar` and `NameChar`.
//!
//! Colons are ordinary name characters; [`Name::local_start`](crate::ast::Name) records the first.

use crate::{
    ast::Name,
    diagnostic::DiagnosticKind,
    span::span,
    utils::{is_name_char, is_name_start_char},
};

use super::{
    Builder,
    error::{PResult, unexpected_char},
};

impl Builder<'_> {
    /// Whether a name starts at `at`.
    pub(super) fn name_starts_at(&self, at: usize) -> bool {
        match self.bytes.get(at) {
            None => false,
            Some(b) if b.is_ascii() => is_name_start_char(*b as char),
            Some(_) => self.source[at..].chars().next().is_some_and(is_name_start_char),
        }
    }

    /// Reads the name here; `InvalidName` on the character there when none starts.
    pub(super) fn expect_name(&mut self) -> PResult<Name> {
        if !self.name_starts_at(self.pos) {
            return unexpected_char(self.source, self.pos, DiagnosticKind::InvalidName);
        }
        Ok(self.read_name())
    }

    /// Reads the name here, which [`Self::name_starts_at`] must have confirmed.
    pub(super) fn read_name(&mut self) -> Name {
        let start = self.pos;
        let mut end = None;
        let mut local_start = None;
        for (i, c) in self.source[start..].char_indices() {
            let is_valid_char = if i == 0 { is_name_start_char(c) } else { is_name_char(c) };
            if !is_valid_char {
                end = Some(start + i);
                break;
            }
            if c == ':' && local_start.is_none() {
                local_start = Some(start + i + 1);
            }
        }
        self.pos = end.unwrap_or(self.source.len());
        #[expect(clippy::cast_possible_truncation)]
        Name { span: span(start, self.pos), local_start: local_start.unwrap_or(start) as u32 }
    }
}

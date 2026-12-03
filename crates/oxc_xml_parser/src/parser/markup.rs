use crate::{diagnostic::DiagnosticKind, parser::error::bad_open, span::span};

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
            Some(b'/') => self.end_tag(),
            Some(_) if self.name_starts_at(self.skip_ws(start + 1)) => self.start_tag(),
            Some(_) => bad_open(self.source, start),
        }
    }
}

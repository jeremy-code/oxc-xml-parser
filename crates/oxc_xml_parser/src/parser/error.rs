//! Free functions that report errors, as in `oxc_htmlish_parser`: `return error(kind, span)`.

use crate::{
    diagnostic::{Diagnostic, DiagnosticKind},
    span::{Span, span},
    utils::skip_whitespace,
};

pub(super) type PResult<T> = Result<T, Diagnostic>;

pub(super) fn error<T>(kind: DiagnosticKind, span: Span) -> PResult<T> {
    Err(Diagnostic::new(kind, span))
}

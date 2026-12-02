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

/// `kind` on the character at `at`, or on the end of input (a zero-width span).
pub(super) fn unexpected_char<T>(source: &str, at: usize, kind: DiagnosticKind) -> PResult<T> {
    let len = source[at..].chars().next().map_or(0, char::len_utf8);
    error(kind, span(at, at + len))
}

/// A `<` at `at` followed by no name (after any whitespace) and by no `/`, `?` or `!`.
pub(super) fn bad_open<T>(source: &str, at: usize) -> PResult<T> {
    let next = skip_whitespace(source.as_bytes(), at + 1);
    if next >= source.len() {
        return error(DiagnosticKind::UnterminatedStartTag, span(at, at + 1));
    }
    unexpected_char(source, next, DiagnosticKind::InvalidName)
}

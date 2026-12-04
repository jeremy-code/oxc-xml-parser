use crate::{
    diagnostic::{Diagnostic, DiagnosticKind},
    span::{Span, span},
    utils::is_whitespace_char,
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

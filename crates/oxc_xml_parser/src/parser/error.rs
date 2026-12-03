use crate::{
    diagnostic::{Diagnostic, DiagnosticKind},
    span::Span,
};

pub(super) type PResult<T> = Result<T, Diagnostic>;

pub(super) fn error<T>(kind: DiagnosticKind, span: Span) -> PResult<T> {
    Err(Diagnostic::new(kind, span))
}

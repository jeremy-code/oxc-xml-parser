//! Parse errors.
//!
//! Only truly broken structure is an error (as in Prettier); the parse stops at the first one.

use std::fmt::Display;

use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub span: Span,
}

impl Diagnostic {
    pub(crate) fn new(kind: DiagnosticKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiagnosticKind {
    /// The source exceeds the maximum supported size (4 GiB).
    SourceTooLong,
    UnterminatedComment,
    UnterminatedCdata,
    UnterminatedDocType,
    UnterminatedStartTag,
    UnterminatedEndTag,
    UnterminatedAttributeValue,
    /// A `/` that no `>` follows in a start tag, or a quote in an attribute name.
    UnexpectedCharacterInTag,
    /// An end tag with no open element to close,
    /// or one that would close an element whose end tag cannot be omitted.
    UnexpectedEndTag,
    /// An end tag that differs from open element's start tag.
    MismatchedEndTag,
    /// Missing `=`, unquoted or missing value, no whitespace between
    /// attributes, or contains `<`.
    InvalidAttribute,
    /// A name was required and none starts here (includes whitespace after `<` or `</`).
    InvalidName,
    /// Non-whitespace text outside the root element.
    UnexpectedText,
    /// No element in the document.
    MissingRoot,
    /// A second top-level element.
    MultipleRoots,
    UnclosedElement,
    /// No `?>`.
    UnterminatedProcessingInstruction,
    /// `<?xml ` anywhere but offset 0.
    MisplacedXmlDeclaration,
    /// Any other `<!...>` (`<!ELEMENT ...>`, and CDATA outside an element).
    UnexpectedDeclaration,
    /// A second DOCTYPE, or one after the root element's start.
    MisplacedDocType,
    /// A DOCTYPE with something other than a name, `SYSTEM`/`PUBLIC` and its quoted literals, `[` or `>` where one belongs.
    InvalidDocType,
    /// A `&` that starts no entity or character reference.
    InvalidReference,
}

impl Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self.kind {
            DiagnosticKind::SourceTooLong => "source exceeds the maximum supported size (4 GiB)",
            DiagnosticKind::UnterminatedComment => "unterminated comment",
            DiagnosticKind::UnterminatedCdata => "unterminated CDATA section",
            DiagnosticKind::UnterminatedDocType => "unterminated doctype",
            DiagnosticKind::UnterminatedStartTag => "unterminated start tag",
            DiagnosticKind::UnterminatedEndTag => "unterminated end tag",
            DiagnosticKind::MismatchedEndTag => "mismatched end tag",
            DiagnosticKind::UnterminatedAttributeValue => "unterminated attribute value",
            DiagnosticKind::UnexpectedCharacterInTag => "unexpected character in tag",
            DiagnosticKind::UnexpectedEndTag => "unexpected end tag",
            DiagnosticKind::InvalidAttribute => "invalid attribute",
            DiagnosticKind::InvalidName => "invalid name",
            DiagnosticKind::UnexpectedText => "unexpected text outside the root element",
            DiagnosticKind::MissingRoot => "missing root element",
            DiagnosticKind::MultipleRoots => "multiple root elements",
            DiagnosticKind::UnclosedElement => "unclosed element",
            DiagnosticKind::UnterminatedProcessingInstruction => {
                "unterminated processing instruction"
            }
            DiagnosticKind::MisplacedXmlDeclaration => "misplaced XML declaration",
            DiagnosticKind::UnexpectedDeclaration => "unexpected declaration",
            DiagnosticKind::MisplacedDocType => "misplaced doctype",
            DiagnosticKind::InvalidDocType => "invalid doctype",
            DiagnosticKind::InvalidReference => "invalid reference",
        };
        write!(f, "{message} at {}..{}", self.span.start, self.span.end)
    }
}

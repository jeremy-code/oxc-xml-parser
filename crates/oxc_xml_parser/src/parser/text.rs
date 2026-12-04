//! Character data.

use memchr::memchr2;

use crate::{
    DiagnosticKind,
    ast::{ContentKinds, NodeKind, Reference, ReferenceKind, Text, Whitespace},
    span::span,
    utils::is_whitespace_char,
};

use super::{
    Builder,
    error::{PResult, error},
};

impl Builder<'_> {
    /// Character data up to the next `<` or `&` as one `Text`; nothing when empty.
    #[expect(clippy::unnecessary_wraps)]
    pub(super) fn text(&mut self) -> PResult<()> {
        let start = self.pos;
        let stop =
            memchr2(b'<', b'&', &self.bytes[start..]).map_or(self.bytes.len(), |i| start + i);
        self.pos = stop;
        if start == stop {
            return Ok(());
        }
        let run = &self.bytes[start..stop];
        let lead = run.iter().take_while(|&&b| is_whitespace_char(b)).count();
        let (content, leading, trailing, kind) = if lead == run.len() {
            // Whitespace only: empty content at the end, the whole run on both edges.
            (
                span(stop, stop),
                classify_whitespace(run),
                classify_whitespace(run),
                ContentKinds::WHITESPACE,
            )
        } else {
            let trail = run.iter().rev().take_while(|&&b| is_whitespace_char(b)).count();
            let content = span(start + lead, stop - trail);
            (
                content,
                classify_whitespace(&run[..lead]),
                classify_whitespace(&run[run.len() - trail..]),
                ContentKinds::TEXT,
            )
        };
        self.note(kind);
        self.push(NodeKind::Text(Text { content, leading, trailing }), span(start, stop));
        Ok(())
    }

    /// `&name;`, `&#digits;` or `&#xhex;`.
    pub(super) fn reference(&mut self) -> PResult<()> {
        let start = self.pos;
        let at = start + 1;

        let (kind, end) = if self.byte(at) == Some(b'#') {
            let hex = self.byte(at + 1) == Some(b'x');
            let digits = at + 1 + usize::from(hex);
            let count = self.bytes[digits..]
                .iter()
                .take_while(|b| if hex { b.is_ascii_hexdigit() } else { b.is_ascii_digit() })
                .count();

            if count == 0 {
                return error(DiagnosticKind::InvalidReference, span(start, start + 1));
            }

            (ReferenceKind::Char, digits + count)
        } else if self.name_starts_at(at) {
            self.pos = at;
            (ReferenceKind::Entity, self.read_name().span.end as usize)
        } else {
            return error(DiagnosticKind::InvalidReference, span(start, start + 1));
        };
        if self.byte(end) != Some(b';') {
            return error(DiagnosticKind::InvalidReference, span(start, start + 1));
        }
        self.pos = end + 1;
        self.note(ContentKinds::REFERENCE);
        self.push(NodeKind::Reference(Reference { kind }), span(start, self.pos));
        Ok(())
    }
}

/// One whitespace edge of a text run. A line break is `\n`, `\r\n` or a lone `\r`.
fn classify_whitespace(edge: &[u8]) -> Whitespace {
    if edge.is_empty() {
        return Whitespace::None;
    }
    let mut breaks = 0;
    for (i, &b) in edge.iter().enumerate() {
        match b {
            b'\n' => breaks += 1,
            b'\r' if edge.get(i + 1) != Some(&b'\n') => breaks += 1,
            _ => {}
        }
    }
    match breaks {
        0 => Whitespace::Space,
        1 => Whitespace::Newline,
        _ => Whitespace::BlankLine,
    }
}

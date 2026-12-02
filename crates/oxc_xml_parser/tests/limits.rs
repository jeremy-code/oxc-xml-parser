//! Large and odd inputs: size limits, extreme shapes, and the byte-level oddities
//! (BOM, NUL, lone surrogates' neighbours) that a `&str` can still carry.
//! Every successful parse also passes the span invariants in `check`.

use std::{
    fmt::Write as _,
    time::{Duration, Instant},
};

use oxc_xml_parser::{Allocator, DiagnosticKind, Parser, ast::NodeId};

mod check;

fn parse_ok(source: &str) -> usize {
    let allocator = Allocator::default();
    let root = Parser::new(&allocator, source).parse().unwrap_or_else(|d| panic!("{d}"));
    check::check(&root, source).unwrap();
    root.nodes.len()
}

fn parse_err(source: &str) -> DiagnosticKind {
    let allocator = Allocator::default();
    Parser::new(&allocator, source).parse().unwrap_err().kind
}

/// Parsing must take about linear time: a quadratic scan on 4 MB would take minutes.
fn fast(source: &str) {
    let start = Instant::now();
    let allocator = Allocator::default();
    let _ = Parser::new(&allocator, source).parse();
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{} bytes took {:?}",
        source.len(),
        start.elapsed()
    );
}

#[test]
fn a_million_levels_deep() {
    let depth = 1_000_000;
    let source = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
    assert_eq!(parse_ok(&source), depth + 1);
}

#[test]
fn a_million_siblings() {
    let source = format!("<r>{}</r>", "<a/>".repeat(1_000_000));
    assert_eq!(parse_ok(&source), 1_000_002);
}

#[test]
fn a_hundred_thousand_attributes() {
    let attributes = (0..100_000).fold(String::new(), |mut out, i| {
        write!(out, " a{i}=\"{i}\"").unwrap();
        out
    });
    assert_eq!(parse_ok(&format!("<r{attributes}/>")), 2);
}

#[test]
fn one_huge_text_comment_cdata_and_attribute() {
    let big = "x".repeat(8 << 20);
    parse_ok(&format!("<r>{big}</r>"));
    parse_ok(&format!("<r><!--{big}--></r>"));
    parse_ok(&format!("<r><![CDATA[{big}]]></r>"));
    parse_ok(&format!("<r a=\"{big}\"/>"));
    parse_ok(&format!("<r><?pi {big}?></r>"));
    parse_ok(&format!("<!DOCTYPE r [<!-- {big} -->]><r/>"));
}

#[test]
fn odd_bytes() {
    // A BOM is the caller's to strip (see `Parser::parse`); left in, it is rejected like any stray character.
    assert_eq!(parse_err("\u{feff}<a/>"), DiagnosticKind::UnexpectedText);
    // NUL and other control characters are carried as text, not rejected (see DIVERGENCES.md, characters-outside-char).
    parse_ok("<a>\0\u{1}\u{b}\u{7f}</a>");
    parse_ok("<a b=\"\0\"/>");
    // The last scalar values, at the end of the source.
    parse_ok("<a>\u{10ffff}</a>");
    parse_ok("<a>\u{fffe}\u{ffff}</a>");
    // Empty and whitespace-only sources.
    for source in ["", " ", "\n\n", "\r\n"] {
        parse_err(source);
    }
    assert_eq!(parse_ok("<a/>"), 2);
    assert_eq!(parse_ok("\r\n<a/>\r\n"), 2);
    // Multi-byte names, around the boundaries of a span.
    parse_ok("<日本 属性=\"値\">é</日本>");
    parse_ok("<a>𝄞</a>");
    assert_eq!(NodeId::DOCUMENT.index(), 0);
}

/// Inputs built to make a rescan quadratic: each is one error or one long construct, repeated.
#[test]
fn no_quadratic_scans() {
    let n = 1 << 22;
    for source in [
        "<".repeat(n),
        "<a ".repeat(n / 3),
        format!("<r>{}", "&".repeat(n)),
        format!("<r>{}", "&#".repeat(n / 2)),
        format!("<r>{}", "&a".repeat(n / 2)),
        format!("<r>{}", "]]>".repeat(n / 3)),
        format!("<r>{}", "]".repeat(n)),
        format!("<r>{}", "<!--".repeat(n / 4)),
        format!("<r>{}", "<![CDATA[".repeat(n / 9)),
        format!("<r>{}", "<?".repeat(n / 2)),
        format!("<r>{}", "-->".repeat(n / 3)),
        format!("<r a=\"{}", "\"".repeat(n)),
        format!("<r a='{}", "&'".repeat(n / 2)),
        format!("<!DOCTYPE r [{}", "<!ENTITY a \"".repeat(n / 12)),
        format!("<!DOCTYPE r [{}", "<!--".repeat(n / 4)),
        format!("<!DOCTYPE r [{}", "'".repeat(n)),
        format!("<r>{}", "</".repeat(n / 2)),
        format!("<r>{}", "<a></b>".repeat(n / 7)),
        format!("<?xml {}", "a='1' ".repeat(n / 6)),
        " ".repeat(n),
        "\r".repeat(n),
        format!("<r>{}</r>", "\n \r\n".repeat(n / 4)),
    ] {
        fast(&source);
    }
}

#[test]
fn source_longer_than_u32_is_an_error_not_an_overflow() {
    // `vec![0; n]` is zeroed lazily, so this costs address space, not memory; NUL is valid UTF-8.
    let source = String::from_utf8(vec![0; u32::MAX as usize + 1]).unwrap();
    assert_eq!(parse_err(&source), DiagnosticKind::SourceTooLong);
}

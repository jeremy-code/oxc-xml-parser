//! AST snapshots: one compact tree per fixture, spans and facts included.
//!
//! A fixture that fails to parse snapshots its diagnostic.
//! Review with `cargo insta review` after an intentional AST change.
//! Also here: random inputs never panic or break an invariant. Size and shape limits are in `limits.rs`.

use std::{fmt::Write as _, fs, path::Path};

use insta::{Settings, assert_snapshot, glob};

use oxc_xml_parser::{
    Allocator, Parser, Span,
    ast::{Attribute, ContentKinds, NodeId, NodeKind, Quote, Root, Whitespace},
};

mod check;

#[test]
fn ast_snapshots() {
    glob!("fixtures/xml/*.xml", |path| {
        let source = fs::read_to_string(path).unwrap();
        let allocator = Allocator::default();
        let out = match Parser::new(&allocator, &source).parse() {
            Ok(root) => {
                check::check(&root, &source).unwrap();
                print(&root, &source)
            }
            Err(diagnostic) => format!("Error: {diagnostic}\n"),
        };
        snapshot(path, &out);
    });
}

fn snapshot(path: &Path, out: &str) {
    let file_name = path.file_name().unwrap().to_str().unwrap();
    let mut settings = Settings::clone_current();
    settings.set_snapshot_path(path.parent().unwrap());
    settings.remove_snapshot_suffix();
    settings.set_prepend_module_to_snapshot(false);
    settings.remove_input_file();
    settings.set_omit_expression(true);
    settings.bind(|| {
        assert_snapshot!(file_name.to_string(), out);
    });
}

fn at(s: Span) -> String {
    format!("{}..{}", s.start, s.end)
}

/// One line per node, indented by depth; nodes are in document order, so no recursion is needed.
fn print(root: &Root<'_>, source: &str) -> String {
    let mut out = String::new();
    let mut depths = vec![0usize; root.nodes.len()];
    for (index, node) in root.nodes.iter().enumerate() {
        let depth = node.parent.map_or(0, |p| depths[p.index()] + 1);
        depths[index] = depth;
        let pad = "  ".repeat(depth);
        let text = |s: Span| format!("{:?}", s.slice(source));
        match &node.kind {
            NodeKind::Document => writeln!(out, "Document {}", at(node.span)).unwrap(),
            NodeKind::Element(el) => {
                let end_tag = el
                    .end_tag
                    .map_or("none".to_owned(), |e| format!("{} name={}", at(e.span), at(e.name)));
                writeln!(
                    out,
                    "{pad}Element {} {} start_tag={} self_closing={} end_tag={end_tag} kinds={}",
                    text(el.name.span),
                    at(node.span),
                    at(el.start_tag),
                    el.self_closing,
                    kinds(el.kinds),
                )
                .unwrap();
                if let Some(prefix) = el.name.namespace_prefix() {
                    writeln!(out, "{pad}  prefix={} local={}", text(prefix), text(el.name.local()))
                        .unwrap();
                }
                for attribute in &el.attributes {
                    writeln!(out, "{pad}  {}", attr(attribute, source)).unwrap();
                }
            }
            NodeKind::Text(t) => writeln!(
                out,
                "{pad}Text {} content={} {} leading={:?} trailing={:?}",
                at(node.span),
                at(t.content),
                text(t.content),
                t.leading,
                t.trailing
            )
            .unwrap(),
            NodeKind::Reference(r) => {
                writeln!(out, "{pad}Reference {} {} {:?}", at(node.span), text(node.span), r.kind)
                    .unwrap();
            }
            NodeKind::Comment(c) => {
                writeln!(out, "{pad}Comment {} content={}", at(node.span), text(c.content))
                    .unwrap();
            }
            NodeKind::Cdata(c) => {
                writeln!(out, "{pad}Cdata {} content={}", at(node.span), text(c.content)).unwrap();
            }
            NodeKind::ProcessingInstruction(pi) => writeln!(
                out,
                "{pad}ProcessingInstruction {} target={} data={}",
                at(node.span),
                text(pi.target(node.span)),
                text(pi.data(node.span))
            )
            .unwrap(),
            NodeKind::XmlDeclaration(declaration) => {
                writeln!(out, "{pad}XmlDeclaration {}", at(node.span)).unwrap();
                for attribute in &declaration.attributes {
                    writeln!(out, "{pad}  {}", attr(attribute, source)).unwrap();
                }
            }
            NodeKind::DocType(doctype) => {
                writeln!(out, "{pad}DocType {} name={}", at(node.span), text(doctype.name))
                    .unwrap();
                if let Some(external) = &doctype.external_id {
                    writeln!(out, "{pad}  {:?}", external.kind).unwrap();
                    for literal in external.public_id.iter().chain([&external.system_id]) {
                        writeln!(
                            out,
                            "{pad}    literal {} {:?} {}",
                            text(literal.span),
                            literal.quote,
                            at(literal.span)
                        )
                        .unwrap();
                    }
                }
                if let Some(subset) = doctype.internal_subset {
                    writeln!(out, "{pad}  internal_subset {} {}", at(subset), text(subset))
                        .unwrap();
                }
            }
        }
    }
    out
}

fn attr(attribute: &Attribute, source: &str) -> String {
    let quote = match attribute.value.quote {
        Quote::Single => "single",
        Quote::Double => "double",
    };
    format!(
        "Attribute {:?}={:?} {quote} {}",
        attribute.name.span.slice(source),
        attribute.value.span.slice(source),
        at(attribute.span())
    )
}

fn kinds(kinds: ContentKinds) -> String {
    let names = [
        (ContentKinds::TEXT, "TEXT"),
        (ContentKinds::WHITESPACE, "WHITESPACE"),
        (ContentKinds::REFERENCE, "REFERENCE"),
        (ContentKinds::CDATA, "CDATA"),
        (ContentKinds::COMMENT, "COMMENT"),
        (ContentKinds::PI, "PI"),
        (ContentKinds::ELEMENT, "ELEMENT"),
    ];
    let set: Vec<&str> =
        names.iter().filter(|(k, _)| kinds.contains(*k)).map(|(_, n)| *n).collect();
    if set.is_empty() { "-".to_owned() } else { set.join("|") }
}

#[test]
fn document_children_skip_whitespace() {
    let allocator = Allocator::default();
    let root = Parser::new(&allocator, "  <a>hi</a>\n").parse().unwrap();
    assert_eq!(root.children(NodeId::DOCUMENT).count(), 1);
}

#[test]
fn text_edges() {
    let allocator = Allocator::default();
    let source = "<a> \n\n x \r\n</a>";
    let root = Parser::new(&allocator, source).parse().unwrap();
    let (element, _) = root.children(NodeId::DOCUMENT).next().unwrap();
    let (_, text) = root.children(element).next().unwrap();
    let NodeKind::Text(t) = &text.kind else { panic!("not text") };
    assert_eq!(t.content.slice(source), "x");
    assert_eq!((t.leading, t.trailing), (Whitespace::BlankLine, Whitespace::Newline));
}

#[test]
fn deep_nesting_needs_no_recursion() {
    let depth = 100_000;
    let source = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
    let allocator = Allocator::default();
    let root = Parser::new(&allocator, &source).parse().unwrap();
    assert_eq!(root.nodes.len(), depth + 1);
    check::check(&root, &source).unwrap();
    let unclosed = "<a>".repeat(depth);
    assert!(Parser::new(&allocator, &unclosed).parse().is_err());
}

/// Random token soup and mutated fixtures: no panic, and every successful parse keeps the invariants.
#[test]
fn random_inputs_never_panic() {
    const TOKENS: &[&str] = &[
        "<",
        ">",
        "/",
        "</",
        "/>",
        "<a",
        "<b:c",
        "a",
        " ",
        "\n",
        "\r",
        "\r\n",
        "\t",
        "=",
        "\"",
        "'",
        "&",
        ";",
        "&amp;",
        "&#x1F;",
        "&#10;",
        "<!--",
        "-->",
        "<![CDATA[",
        "]]>",
        "<?",
        "?>",
        "<?xml ",
        "<!DOCTYPE",
        "<!",
        "é",
        "日",
        "\u{feff}",
        "x",
        "1",
        ":",
        "-",
        "\u{10000}",
        "\0",
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % n as u64).unwrap()
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xml");
    let fixtures: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "xml"))
        .map(|p| fs::read_to_string(p).unwrap())
        .collect();
    for round in 0..30_000 {
        let source = if round % 2 == 0 {
            {
                let count = next(24);
                let mut s = String::new();
                for _ in 0..count {
                    s.push_str(TOKENS[next(TOKENS.len())]);
                }
                s
            }
        } else {
            // A fixture with a few random insertions and cuts, on character boundaries
            let mut s = fixtures[next(fixtures.len())].clone();
            for _ in 0..=next(3) {
                let mut start = next(s.len() + 1);
                while !s.is_char_boundary(start) {
                    start -= 1;
                }
                if next(2) == 0 {
                    s.insert_str(start, TOKENS[next(TOKENS.len())]);
                } else {
                    let mut end = (start + next(6)).min(s.len());
                    while !s.is_char_boundary(end) {
                        end += 1;
                    }
                    s.replace_range(start..end, "");
                }
            }
            s
        };
        let allocator = Allocator::default();
        if let Ok(root) = Parser::new(&allocator, &source).parse()
            && let Err(message) = check::check(&root, &source)
        {
            panic!("{source:?}: {message}");
        }
    }
}

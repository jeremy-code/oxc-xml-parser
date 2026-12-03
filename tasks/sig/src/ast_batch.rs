//! `ast-batch`: reads a JSON array of sources on stdin, prints a JSON array with, per source,
//! the whole AST (byte spans, content facts) as nested objects, or the error message as a string.
//! The input of `tasks/differential/m5.ts`, the formatter adequacy check: everything a printer
//! gets from the parser is in this output, and nothing else. Offsets are UTF-8 bytes.

#![expect(clippy::print_stdout)]

use std::io::Read;

use oxc_xml_parser::{
    Allocator, Parser, Span,
    ast::{Attribute, ContentKinds, NodeId, NodeKind, Quote, Literal, Root, Whitespace},
};
use serde_json::{Value, json};

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("read stdin");
    let sources: Vec<String> = serde_json::from_str(&input).expect("a JSON array of strings");
    let out: Vec<Value> = sources
        .iter()
        .map(|source| {
            let allocator = Allocator::default();
            match Parser::new(&allocator, source).parse() {
                Ok(root) => tree(&root),
                Err(diagnostic) => json!(diagnostic.to_string()),
            }
        })
        .collect();
    println!("{}", serde_json::to_string(&out).unwrap());
}

fn span(s: Span) -> Value {
    json!([s.start, s.end])
}

fn quoted(q: &Literal) -> Value {
    json!({ "span": span(q.span), "quote": match q.quote { Quote::Single => "'", Quote::Double => "\"" } })
}

fn attributes(attributes: &[Attribute]) -> Value {
    attributes
        .iter()
        .map(|a| json!({ "name": span(a.name.span), "value": quoted(&a.value), "span": span(a.span()) }))
        .collect()
}

fn whitespace(w: Whitespace) -> &'static str {
    match w {
        Whitespace::None => "none",
        Whitespace::Space => "space",
        Whitespace::Newline => "newline",
        Whitespace::BlankLine => "blank",
    }
}

fn kinds(k: ContentKinds) -> Vec<&'static str> {
    [
        (ContentKinds::TEXT, "text"),
        (ContentKinds::WHITESPACE, "whitespace"),
        (ContentKinds::REFERENCE, "reference"),
        (ContentKinds::CDATA, "cdata"),
        (ContentKinds::COMMENT, "comment"),
        (ContentKinds::PI, "pi"),
        (ContentKinds::ELEMENT, "element"),
    ]
    .into_iter()
    .filter(|(kind, _)| k.contains(*kind))
    .map(|(_, name)| name)
    .collect()
}

/// Bottom-up over the flat node list (children follow their parent), so no recursion.
fn tree(root: &Root<'_>) -> Value {
    let mut values: Vec<Option<Value>> = vec![None; root.nodes.len()];
    for index in (0..root.nodes.len()).rev() {
        let id = NodeId::from_index(index);
        let node = &root[id];
        let mut children = || -> Vec<Value> {
            root.children(id).map(|(child, _)| values[child.index()].take().unwrap()).collect()
        };
        let at = span(node.span);
        let value = match &node.kind {
            NodeKind::Document => json!({ "k": "doc", "children": children() }),
            NodeKind::Element(el) => json!({
                "k": "el", "span": at, "name": span(el.name.span), "start_tag": span(el.start_tag),
                "self_closing": el.self_closing, "kinds": kinds(el.kinds),
                "end_tag": el.end_tag.map(|e| json!({ "span": span(e.span), "name": span(e.name) })),
                "attributes": attributes(&el.attributes), "children": children(),
            }),
            NodeKind::Text(t) => json!({
                "k": "t", "span": at, "content": span(t.content),
                "leading": whitespace(t.leading), "trailing": whitespace(t.trailing),
            }),
            NodeKind::Reference(_) => json!({ "k": "r", "span": at }),
            NodeKind::Comment(c) => json!({ "k": "c", "span": at, "content": span(c.content) }),
            NodeKind::Cdata(c) => json!({ "k": "cd", "span": at, "content": span(c.content) }),
            NodeKind::ProcessingInstruction(pi) => json!({
                "k": "pi", "span": at, "target": span(pi.target(node.span)), "data": span(pi.data(node.span)),
            }),
            NodeKind::XmlDeclaration(d) => {
                json!({ "k": "xd", "span": at, "attributes": attributes(&d.attributes) })
            }
            NodeKind::DocType(d) => json!({
                "k": "dt", "span": at, "name": span(d.name),
                "external": d.external_id.as_ref().map(|e| json!({
                    "public": e.public_id.as_ref().map(quoted), "system": quoted(&e.system_id),
                })),
                "subset": d.internal_subset.map(span),
            }),
        };
        values[index] = Some(value);
    }
    values[0].take().unwrap()
}

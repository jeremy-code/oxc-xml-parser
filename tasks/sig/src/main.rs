//! `sig-batch`: reads a JSON array of sources on stdin, prints a JSON array with,
//! per source, its structural signature, the error message as a string,
//! or `"invariant: …"` when the AST breaks one (`tests/check`).
//! The subprocess bridge for `tasks/differential/src/run.ts`, which builds the same shape from the oracle.
//!
//! - element: `["el", name, flags, attrs, children]`, flags from `/` (written `/>`), `e` (end tag)
//! - attribute: `[name, literal]`, the literal as written, quotes included
//! - `["t" | "r" | "x", raw]`: text, reference, CDATA
//! - `["c", content]`: comment, without its delimiters
//! - `["pi", target, data]`: processing instruction
//! - `["xd", attrs]`: XML declaration
//! - `["dt", name, external id]`, the external id `null`, `["SYSTEM", literal]` or `["PUBLIC", public, system]`

#[path = "../../../crates/oxc_xml_parser/tests/check/mod.rs"]
mod check;

use oxc_xml_parser::{
    Allocator, Parser, Span,
    ast::{Attribute, Element, ExternalIdKind, Literal, NodeId, NodeKind, Quote, Root},
};
use serde_json::{Value, json};

fn main() {
    let buf = std::io::read_to_string(std::io::stdin()).unwrap();
    let inputs: Vec<String> = serde_json::from_str(&buf).expect("JSON array of strings");
    let mut allocator = Allocator::default();
    let outputs: Vec<Value> = inputs
        .iter()
        .map(|source| {
            let sig = match Parser::new(&allocator, source).parse() {
                Ok(root) => match check::check(&root, NodeId::DOCUMENT)
                    .and_then(|()| check::check_source(&root, source))
                {
                    Ok(()) => children(source, &root, NodeId::DOCUMENT),
                    Err(broken) => Value::String(format!("invariant: {broken}")),
                },
                Err(diagnostic) => Value::String(diagnostic.to_string()),
            };
            allocator.reset();
            sig
        })
        .collect();
    serde_json::to_writer(std::io::stdout().lock(), &outputs).unwrap();
}

fn children(source: &str, root: &Root<'_>, id: NodeId) -> Value {
    root.children(id).map(|(child, _)| node(source, root, child)).collect()
}

fn node(source: &str, root: &Root<'_>, id: NodeId) -> Value {
    let node = &root[id];
    let raw = |kind: &str| json!([kind, node.span.slice(source)]);
    match &node.kind {
        NodeKind::Document => unreachable!(),
        NodeKind::Element(el) => element(source, root, id, el),
        NodeKind::Text(_) => raw("t"),
        NodeKind::Reference(_) => raw("r"),
        NodeKind::Comment(n) => json!(["c", n.content.slice(source)]),
        NodeKind::Cdata(_) => raw("x"),
        NodeKind::ProcessingInstruction(pi) => {
            json!(["pi", pi.target(node.span).slice(source), pi.data(node.span).slice(source)])
        }
        NodeKind::XmlDeclaration(d) => json!(["xd", attributes(source, &d.attributes)]),
        NodeKind::DocType(d) => {
            let external = d.external_id.as_ref().map(|e| match e.kind {
                ExternalIdKind::System => json!(["SYSTEM", literal(source, &e.system_id)]),
                ExternalIdKind::Public => json!([
                    "PUBLIC",
                    literal(source, e.public_id.as_ref().unwrap()),
                    literal(source, &e.system_id)
                ]),
            });
            json!(["dt", d.name.slice(source), external])
        }
    }
}

/// A literal as written, quotes included.
fn literal(source: &str, literal: &Literal) -> String {
    let quote = match literal.quote {
        Quote::Single => '\'',
        Quote::Double => '"',
    };
    format!("{quote}{}{quote}", literal.span.slice(source))
}

fn attributes(source: &str, attributes: &[Attribute]) -> Vec<Value> {
    let name = |span: Span| span.slice(source);
    attributes.iter().map(|a| json!([name(a.name.span), literal(source, &a.value)])).collect()
}

fn element(source: &str, root: &Root<'_>, id: NodeId, el: &Element<'_>) -> Value {
    let mut flags = String::new();
    if el.self_closing {
        flags.push('/');
    }
    if el.end_tag.is_some() {
        flags.push('e');
    }
    json!([
        "el",
        el.name.span.slice(source),
        flags,
        attributes(source, &el.attributes),
        children(source, root, id)
    ])
}

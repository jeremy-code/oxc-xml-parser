//! `sig-batch`: reads a JSON array of sources on stdin, prints a JSON array with,
//! per source, its structural signature, the error message as a string,
//! or `"invariant: …"` when the AST breaks one (`tests/check`).
//! The subprocess bridge for `tasks/differential/run.ts`, which builds the same shape from the oracle.
//!
//! The signature is `["doc", children]`, each child one of:
//!
//! - element: `["el", name, flags, attrs, children]`, flags from `/` (written `/>`) and `e` (end tag);
//!   an attribute is `[name, literal]` with the literal as written, quotes included
//! - `["t", raw]` text run, `["r", raw]` reference, `["c", content]` comment, `["cd", content]` CDATA
//! - `["pi", target, data]`, `["xd", attrs]` XML declaration
//! - `["dt", name, external id]`, the external id `null`, `["SYSTEM", literal]` or `["PUBLIC", public, system]`
//!
//! A subset of the oracle's shape: it has no node for whitespace between top-level constructs, and nor do we.

#![expect(clippy::print_stdout)]

#[path = "../../../crates/oxc_xml_parser/tests/check/mod.rs"]
mod check;

use std::io::Read;

use oxc_xml_parser::{
    Allocator, Parser, Span,
    ast::{Attribute, ExternalIdKind, Literal, NodeId, NodeKind, Root},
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
                Ok(root) => match check::check(&root, source) {
                    Ok(()) => signature(&root, source),
                    Err(message) => json!(format!("invariant: {message}")),
                },
                Err(diagnostic) => json!(diagnostic.to_string()),
            }
        })
        .collect();
    println!("{}", serde_json::to_string(&out).unwrap());
}

/// Built bottom-up over the flat node list (children come after their parent), so no recursion.
fn signature(root: &Root<'_>, source: &str) -> Value {
    let text = |span: Span| span.slice(source);
    let literal = |quoted: &Literal| {
        let quote = match quoted.quote {
            oxc_xml_parser::ast::Quote::Single => '\'',
            oxc_xml_parser::ast::Quote::Double => '"',
        };
        format!("{quote}{}{quote}", text(quoted.span))
    };
    let attributes = |attributes: &[Attribute]| -> Vec<Value> {
        attributes.iter().map(|a| json!([text(a.name.span), literal(&a.value)])).collect()
    };
    let mut values: Vec<Option<Value>> = vec![None; root.nodes.len()];
    for index in (0..root.nodes.len()).rev() {
        let id = NodeId::from_index(index);
        let node = &root[id];
        let mut children = || -> Vec<Value> {
            root.children(id).map(|(child, _)| values[child.index()].take().unwrap()).collect()
        };
        let value = match &node.kind {
            NodeKind::Document => json!(["doc", children()]),
            NodeKind::Element(el) => {
                let mut flags = String::new();
                if el.self_closing {
                    flags.push('/');
                }
                if el.end_tag.is_some() {
                    flags.push('e');
                }
                json!(["el", text(el.name.span), flags, attributes(&el.attributes), children()])
            }
            NodeKind::Text(_) => json!(["t", text(node.span)]),
            NodeKind::Reference(_) => json!(["r", text(node.span)]),
            NodeKind::Comment(c) => json!(["c", text(c.content)]),
            NodeKind::Cdata(c) => json!(["cd", text(c.content)]),
            NodeKind::ProcessingInstruction(pi) => {
                json!(["pi", text(pi.target(node.span)), text(pi.data(node.span))])
            }
            NodeKind::XmlDeclaration(d) => json!(["xd", attributes(&d.attributes)]),
            NodeKind::DocType(d) => {
                let external = d.external_id.as_ref().map(|e| match e.kind {
                    ExternalIdKind::System => json!(["SYSTEM", literal(&e.system_id)]),
                    ExternalIdKind::Public => json!([
                        "PUBLIC",
                        literal(e.public_id.as_ref().unwrap()),
                        literal(&e.system_id)
                    ]),
                });
                json!(["dt", text(d.name), external])
            }
        };
        values[index] = Some(value);
    }
    values[0].take().unwrap()
}

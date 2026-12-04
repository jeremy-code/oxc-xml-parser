//! AST snapshots: one compact tree per fixture, spans and facts included.
//!
//! A fixture that fails to parse snapshots its diagnostic.
//! Review with `cargo insta review` after an intentional AST change.
//! Also here: random inputs never panic or break an invariant. Size and shape limits are in `limits.rs`.

use std::{fmt::Write as _, fs, path::Path};

use insta::{Settings, assert_snapshot, glob};

use oxc_xml_parser::{
    Allocator, Parser, Span,
    ast::{Attribute, NodeId, NodeKind, Quote, Root, Whitespace},
};

mod check;

#[test]
fn ast_snapshots() {
    glob!("fixtures/*/*.xml", |path| {
        let source = fs::read_to_string(path).unwrap();
        let allocator = Allocator::default();
        let out = match Parser::new(&allocator, &source).parse() {
            Ok(root) => {
                check::check(&root, NodeId::DOCUMENT).unwrap();
                let mut printer =
                    Printer { source: &source, root: &root, out: String::new(), depth: 0 };
                printer.children(NodeId::DOCUMENT);
                printer.out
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

struct Printer<'s, 'a> {
    source: &'s str,
    root: &'s Root<'a>,
    out: String,
    depth: usize,
}

impl Printer<'_, '_> {
    fn line(&mut self, text: &str) {
        self.out.push_str(&"  ".repeat(self.depth));
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn children(&mut self, id: NodeId) {
        self.depth += 1;
        for (child, _) in self.root.children(id) {
            self.node(child);
        }
        self.depth -= 1;
    }

    fn node(&mut self, id: NodeId) {
        let node = &self.root[id];
        let q = |span| quoted(self.source, span);
        let head = match &node.kind {
            NodeKind::Document => format!("Document {}", q(node.span)),
            NodeKind::Element(el) => {
                let mut head = format!("Element {}", q(el.name.span));
                if el.self_closing {
                    head.push_str(" self_closing");
                }
                match el.end_tag {
                    Some(tag) => {
                        write!(head, " end_tag={}", q(tag.span)).unwrap();
                        if tag.name.slice(self.source) != el.name.span.slice(self.source) {
                            write!(head, " end_name={}", q(tag.name)).unwrap();
                        }
                    }
                    None => write!(head, " no_end_tag span_end={}", node.span.end).unwrap(),
                }

                head
            }
            NodeKind::Text(text) => {
                let ws = |w: Whitespace| match w {
                    Whitespace::None => "-",
                    Whitespace::Space => "sp",
                    Whitespace::Newline => "nl",
                    Whitespace::BlankLine => "bl",
                };
                let content = if text.is_whitespace_only() {
                    String::new()
                } else {
                    format!(" content={}", q(text.content))
                };
                format!(
                    "Text {} ({}|{}){content}",
                    q(node.span),
                    ws(text.leading),
                    ws(text.trailing)
                )
            }
            NodeKind::Reference(r) => {
                format!("Reference {} {} {:?}", q(node.span), q(node.span), r.kind)
            }
            NodeKind::Comment(n) => {
                format!("Comment content={}", q(n.content))
            }
            NodeKind::Cdata(c) => {
                format!("Cdata {} content={}", q(node.span), q(c.content))
            }
            NodeKind::ProcessingInstruction(pi) => format!(
                "ProcessingInstruction {} target={} data={}",
                q(node.span),
                q(pi.target(node.span)),
                q(pi.data(node.span))
            ),
            NodeKind::XmlDeclaration(_) => {
                format!("XmlDeclaration {}", q(node.span))
            }
            NodeKind::DocType(doctype) => {
                let mut head = format!("DocType {} name={}", q(node.span), q(doctype.name));
                if let Some(external) = &doctype.external_id {
                    write!(head, "  {:?}", external.kind).unwrap();
                    for literal in external.public_id.iter().chain([&external.system_id]) {
                        write!(
                            head,
                            "    literal {} {:?} {}",
                            q(literal.span),
                            literal.quote,
                            q(literal.span)
                        )
                        .unwrap();
                    }
                }
                if let Some(subset) = doctype.internal_subset {
                    write!(head, "  internal_subset {} {}", q(subset), q(subset)).unwrap();
                }
                head
            }
        };
        self.line(&head);
        match &node.kind {
            NodeKind::Element(el) => {
                self.depth += 1;
                for attribute in &el.attributes {
                    self.attribute(attribute);
                }
                self.depth -= 1;
            }
            NodeKind::XmlDeclaration(decl) => {
                self.depth += 1;
                for attribute in &decl.attributes {
                    self.attribute(attribute);
                }
                self.depth -= 1;
            }
            _ => {}
        }
        self.children(id);
    }

    fn attribute(&mut self, attribute: &Attribute) {
        let mut line = format!("@{}", quoted(self.source, attribute.name.span));
        let quote = match attribute.value.quote {
            Quote::Single => "'",
            Quote::Double => "\"",
        };
        write!(line, " ={quote} {}", quoted(self.source, attribute.value.span)).unwrap();
        self.line(&line);
    }
}

/// `[a..b] "slice"`: the slice makes offsets reviewable.
fn quoted(source: &str, span: Span) -> String {
    format!("[{}..{}] {:?}", span.start, span.end, span.slice(source))
}

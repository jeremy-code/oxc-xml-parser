//! AST snapshots: one compact tree per fixture, spans and facts included.
//!
//! A fixture that fails to parse snapshots its diagnostic.
//! Review with `cargo insta review` after an intentional AST change.

use std::{fmt::Write as _, fs, path::Path};

use insta::{Settings, assert_snapshot, glob};

use oxc_xml_parser::{
    Allocator, Parser, Span,
    ast::{
        Attribute, ContentKinds, ExternalIdKind, Literal, NodeId, NodeKind, Quote, Root, Whitespace,
    },
};

mod check;

#[test]
fn ast_snapshots() {
    glob!("fixtures/xml/*.xml", |path| {
        let source = fs::read_to_string(path).unwrap();
        let allocator = Allocator::default();
        let out = match Parser::new(&allocator, &source).parse() {
            Ok(root) => {
                check::check(&root, NodeId::DOCUMENT).unwrap();
                check::check_source(&root, &source).unwrap();
                let mut printer =
                    Printer { source: &source, root: &root, out: String::new(), depth: 0 };
                printer.line("Root");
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
            NodeKind::Document => unreachable!(),
            NodeKind::Element(el) => {
                let mut head = format!("Element {}", q(el.name.span));
                if let Some(prefix) = el.name.namespace_prefix() {
                    write!(head, " prefix={}", q(prefix)).unwrap();
                }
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
                write!(
                    head,
                    " start_tag=[{}..{}] kinds={}",
                    el.start_tag.start,
                    el.start_tag.end,
                    kinds(el.kinds)
                )
                .unwrap();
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
            NodeKind::Reference(n) => format!("Reference {} {:?}", q(node.span), n.kind),
            NodeKind::Comment(n) => format!("Comment content={}", q(n.content)),
            NodeKind::Cdata(n) => format!("Cdata {} content={}", q(node.span), q(n.content)),
            NodeKind::ProcessingInstruction(n) => format!(
                "ProcessingInstruction target={} data={}",
                q(n.target(node.span)),
                q(n.data(node.span))
            ),
            NodeKind::XmlDeclaration(_) => format!("XmlDeclaration {}", q(node.span)),
            NodeKind::DocType(n) => format!("DocType {} name={}", q(node.span), q(n.name)),
        };
        self.line(&head);
        match &node.kind {
            NodeKind::Element(el) => self.attributes(&el.attributes),
            NodeKind::XmlDeclaration(declaration) => self.attributes(&declaration.attributes),
            NodeKind::DocType(doctype) => {
                self.depth += 1;
                if let Some(external) = &doctype.external_id {
                    let kind = match external.kind {
                        ExternalIdKind::System => "SYSTEM",
                        ExternalIdKind::Public => "PUBLIC",
                    };
                    for (label, literal) in external
                        .public_id
                        .iter()
                        .map(|l| ("public", l))
                        .chain([("system", &external.system_id)])
                    {
                        self.line(&format!("% {kind} {label} {}", self.literal(literal)));
                    }
                }
                if let Some(subset) = doctype.internal_subset {
                    self.line(&format!("% internal_subset {}", quoted(self.source, subset)));
                }
                self.depth -= 1;
            }
            _ => {}
        }
        self.children(id);
    }

    fn attributes(&mut self, attributes: &[Attribute]) {
        self.depth += 1;
        for attribute in attributes {
            let line = format!(
                "@{} ={}",
                quoted(self.source, attribute.name.span),
                self.literal(&attribute.value)
            );
            self.line(&line);
        }
        self.depth -= 1;
    }

    /// `" [62..63] "a"`: the quote it is written with, then the value.
    fn literal(&self, literal: &Literal) -> String {
        let quote = match literal.quote {
            Quote::Single => "'",
            Quote::Double => "\"",
        };
        format!("{quote} {}", quoted(self.source, literal.span))
    }
}

/// `[a..b] "slice"`: the slice makes offsets reviewable.
fn quoted(source: &str, span: Span) -> String {
    format!("[{}..{}] {:?}", span.start, span.end, span.slice(source))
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

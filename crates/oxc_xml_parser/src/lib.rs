//! oxc-xml-parser parses XML and XML-based template languages
//! into a span-faithful typed AST, designed for building formatters.
//!
//! ## Basic Usage
//!
//! ```rust
//! // use oxc_xml_parser::{Allocator, Parser, ast::NodeId};
//!
//! // let allocator = Allocator::default();
//! // let root = Parser::new(&allocator, "<p>Hello</p>\n").parse().unwrap();
//! // `<p>` and the trailing line break, under the document node.
//! // assert_eq!(root.children(NodeId::DOCUMENT).count(), 2);
//! ```

pub mod ast;
mod diagnostic;
mod parser;
mod span;
mod utils;

pub use diagnostic::{Diagnostic, DiagnosticKind};
pub use oxc_allocator::Allocator;
pub use parser::Parser;
pub use span::Span;

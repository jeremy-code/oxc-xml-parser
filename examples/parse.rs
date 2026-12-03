#![expect(clippy::print_stdout)]
use oxc_xml_parser::{Allocator, Parser};

fn main() {
    let path = std::env::args().nth(1).expect("usage: parse <file>");
    let source = std::fs::read_to_string(&path).expect("failed to read file");
    let allocator = Allocator::default();
    match Parser::new(&allocator, &source).parse() {
        Ok(root) => println!("{root:#?}"),
        Err(diagnostic) => println!("Error: {diagnostic}"),
    }
}

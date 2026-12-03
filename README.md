# oxc-xml-parser

`oxc-xml-parser` parses XML and XML-based languages into a span-faithful typed AST, designed for building formatters.

## Example

```rust
use oxc_xml_parser::{Allocator, Parser};

let allocator = Allocator::default();
let root = Parser::new(&allocator, "<p>Hello</p>\n").parse().unwrap();
println!("{root:#?}");
```

## License

MIT

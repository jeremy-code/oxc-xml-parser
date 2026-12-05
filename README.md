# oxc-xml-parser

`oxc-xml-parser` parses XML and XML-based languages into a span-faithful typed AST, designed for building formatters.

How XML is read, and why, is in [AGENTS.md](./AGENTS.md).
Deliberate differences from the oracle are listed in [DIVERGENCES.md](./DIVERGENCES.md).

## Example

```rust
use oxc_xml_parser::{Allocator, Parser};

let allocator = Allocator::default();
let root = Parser::new(&allocator, "<p>Hello</p>\n").parse().unwrap();
println!("{root:#?}");
```

## License

MIT

# oxc-xml-parser

`oxc-xml-parser` is a loose, span-faithful XML parser that builds a typed, arena-allocated AST, designed for building formatters.
It aims to give an XML formatter the structure `@prettier/plugin-xml` works from, with children in source order and every name, value and text run a span into the source.

> **Status:** pre-release. The parser reads all XML markup, is checked against `@xml-tools/parser` and the W3C conformance suite, and a formatter built on its AST reproduces `@prettier/plugin-xml`'s output.

How XML is read, and why, is in [AGENTS.md](https://github.com/oxc-project/oxc-xml-parser/blob/main/AGENTS.md).
Deliberate differences from the oracle are listed in [DIVERGENCES.md](https://github.com/oxc-project/oxc-xml-parser/blob/main/DIVERGENCES.md); see also [FORMATTER.md](https://github.com/oxc-project/oxc-xml-parser/blob/main/FORMATTER.md) and [CONFORMANCE.md](https://github.com/oxc-project/oxc-xml-parser/blob/main/CONFORMANCE.md).

## Example

```rust
use oxc_xml_parser::{Allocator, Parser};

let allocator = Allocator::default();
let root = Parser::new(&allocator, "<a>hi</a>\n").parse().unwrap();
println!("{root:#?}");
```

## License

MIT

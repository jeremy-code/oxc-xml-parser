# oxc-xml-parser

## Parser implementation

@xml-tools/parser distinguishes between two variants: "document" and "content". They correspond to the following in this AST:

### Document

- XmlDeclaration `<?xml`
- DocType `<!DOCTYPE`
- Element
- Comment `<!--`
- ProcessingIntruction `<?`
- Text (whitespace-only)

### Content

- Element
- Text (with or without whitespace)
- Reference `&*;` `%*;`
- CDATA
- ProcessingInstruction `<?`
- Comment

Since our AST doesn't have a separate type for whitespace, `skip_ws` will be used when appropriate in the document level. An observation you can gleam from this is that, excluding whitespace, all top-level nodes will be of format `<...>` (i.e. [markup](https://www.w3.org/TR/xml/#dt-markup) or [comments](https://www.w3.org/TR/xml/#dt-comment)). These nodes will be parsed in `Builder::markup`.

These nodes will need special handling:

- XmlDeclaration:
- CDATA - It can appear only as content despite being of format `<...>`. `Builder::markup` should accept an `in_element` argument and throw if it is false (i.e. called at `document_level`).

According to the XML specification, there must be exactly one element that is the [root](https://www.w3.org/TR/xml/#dt-root). Since content can only appear inside an element, it follows that this root element contains all non-whitespace text, references, and CDATA.

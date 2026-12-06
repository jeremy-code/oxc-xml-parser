# oxc-xml-parser

This parser is based on the implementation of [`@prettier/plugin-xml`](https://github.com/prettier/plugin-xml/blob/63fd7278773b0d96b019e344bda685acb1b3ed79) and [`@xml-tools/parser`](https://github.com/SAP/app-studio-toolkit/tree/main/projects/xml-tools/packages/parser), which are licensed under [MIT](https://github.com/prettier/plugin-xml/blob/63fd7278773b0d96b019e344bda685acb1b3ed79/LICENSE) and [Apache 2.0](https://github.com/SAP/app-studio-toolkit/blob/main/LICENSE), respectively.

## Why a separate parser from `oxc-htmlish-parser`?

- In XML, [all elements must be closed](https://www.w3.org/TR/xml/#sec-logical-struct), which is not true in HTML (e.g. `<br>`).
- In XML, `<div />` is equivalent to `<div></div>`. In HTML, [this is false](https://github.com/sveltejs/svelte/issues/11052).
- Element and attribute names are case-sensitive in XML (e.g. `<DIV>` and `<div>` are different).
- In HTML, attribute values may be unquoted, such as numeric values (`<td rowspan=3>`) or [minimized attributes](https://www.w3.org/TR/xhtml1/#h-4.5) (`<dl compact>`). In XML, attribute values are ALWAYS quoted. They also cannot include the character "<".
- [Overlapping elements](https://www.w3.org/TR/xhtml1/#h-4.1) (`<p>a<em>bc</p></em>`) are allowed in HTML, but not in XML.
- In XML, [all whitespace holds semantic meaning](https://github.com/prettier/plugin-xml#whitespace).
- Processing instructions do not exist in HTML.
- Names in XML (both in XML 1.0 and 1.1) have fairly strict restrictions. They cannot start with a number, dash, period, etc. They also must be a member of a fairly [strict range of characters](https://www.w3.org/TR/xml/#NT-NameChar).
- In general, XML has much stricter requirements than HTML. The standard claims that [parsers must abort upon reaching fatal errors](https://www.w3.org/TR/xml/#dt-error).

## High-level goals

- Children should be able to be iterated through in source order; Prettier must [sort element fragments by offset to do this](https://github.com/prettier/plugin-xml/blob/9f24f1f59fcc8c42d1cd6cee86092bbc61d77644/src/printer.js#L459).
- Should adhere to the [XML 1.0 (fifth edition)](https://www.w3.org/TR/xml/) standard

## AST

`@prettier/plugin-xml` uses a [simplified AST representation](https://github.com/prettier/plugin-xml/blob/63fd7278773b0d96b019e344bda685acb1b3ed79/src/parser.js) derived from `@xml-tools/parser`'s CST. Prettier's simplified AST has ten nodes; this parser has nine.

A table of the corresponding AST nodes for the three trees is shown:

<table><thead>
  <tr>
    <th><code>@prettier/plugin-xml</code></th>
    <th><code>@xml-tools/parser</code></th>
    <th>oxc-xml-parser</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td>attribute</td>
    <td><a href="https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L142">attribute</a></td>
    <td>Attribute<sup>[2]</sup></td>
  </tr>
  <tr>
    <td rowspan="2">chardata</td>
    <td>TEXT</td>
    <td rowspan="2">Text<sup>[3]</sup></td>
  </tr>
  <tr>
    <td>SEA_WS</td>
  </tr>
  <tr>
    <td rowspan="2">content</td>
    <td rowspan="2"><a href="https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L87">content</a></td>
    <td>Cdata</td>
  </tr>
  <tr>
    <td>*<sup>[1]</sup></td>
  </tr>
  <tr>
    <td>docTypeDecl</td>
    <td>DocType</td>
    <td>DocType</td>
  </tr>
  <tr>
    <td>document</td>
    <td><a href="https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L16">document</a></td>
    <td>Document</td>
  </tr>
  <tr>
    <td>element</td>
    <td><a href="https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L100">element</a></td>
    <td>Element</td>
  </tr>
  <tr>
    <td>externalId</td>
    <td><a href="https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L64">externalID</a></td>
    <td>ExternalId<sup>[2]</sup></td>
  </tr>
  <tr>
    <td rowspan="3">misc</td>
    <td>Comment</td>
    <td>Comment</td>
  </tr>
  <tr>
    <td>PROCESSING_INSTRUCTION</td>
    <td>ProcessingInstruction</td>
  </tr>
  <tr>
    <td>SEA_WS</td>
    <td>*<sup>[3]</sup></td>
  </tr>
  <tr>
    <td>prolog</td>
    <td>XMLDeclOpen</td>
    <td>XmlDeclaration</td>
  </tr>
  <tr>
    <td rowspan="2">reference</td>
    <td>CharRef</td>
    <td rowspan="2">Reference<sup>[4]</sup></td>
  </tr>
  <tr>
    <td>EntityRef</td>
  </tr>
</tbody>
</table>

### Notes

1. `content` (which is a node consisting of any of the following: `Cdata`, `Comment`, `chardata`, `element`, `PROCESSING_INSTRUCTION`, `reference`) no longer exists. Instead, a state machine that follows [the grammar in @xml-tools/parser](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L16-L38) will be used. `Builder::stack` will keep track of the current open element. When the stack is empty, `Builder::document_level()` will parse the following nodes: `XmlDeclaration`, `DocType`, `Element` (root), `Comment`, `ProcessingInstruction`, skipping whitespace. According to the XML specification, there must be exactly one element that is the [root](https://www.w3.org/TR/xml/#dt-root); it follows that all nodes of type `content` (i.e. parsed by `Builder::content()`) can only exist in this root. An observation you can glean from this is that the only nodes that can exist in both the document level and the content level are of format `<...>` (i.e. [markup](https://www.w3.org/TR/xml/#dt-markup) or [comments](https://www.w3.org/TR/xml/#dt-comment)). These nodes will be parsed in `Builder::markup()`. Since CData can appear only as `content` despite being of format `<...>`, `Builder::markup()` should accept an `in_element` argument and throw if it is false (i.e. called at `document_level`).

2. `attribute` and `externalID` will not be nodes in this tree. `Attribute` must be a member of either [`Element`](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L114) or [`XmlDeclaration`](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/lib/parser.js#L43). `externalID` will be a member of `DocType`.

3. Text and whitespace will be stored as one node: `Text`, with members `content`, `leading`, `trailing`, as in `oxc-htmlish-parser`. Whitespace-only text has a zero-width span for content. This is necessary as [all whitespace has meaning in XML](https://www.w3.org/TR/xml/#sec-white-space). However, whitespace at the document level will be ignored as "\[t]he root element of any document is considered to have signaled no intentions as regards application space handling."

4. References are their own node, as [prettier formats them as their own fragments](https://github.com/prettier/plugin-xml/blob/9f24f1f59fcc8c42d1cd6cee86092bbc61d77644/src/printer.js#L340-L351).

## Changes to `oxc-htmlish-parser`

- Since prettier can keep [at most one blank line between siblings](https://github.com/prettier/plugin-xml/blob/9f24f1f59fcc8c42d1cd6cee86092bbc61d77644/src/printer.js#L507), an additional `Whitespace::BlankLink` will denote two or more line breaks.
- Since prettier makes formatting decisions [based on the kinds of content that can exist within an element](https://github.com/prettier/plugin-xml/blob/9f24f1f59fcc8c42d1cd6cee86092bbc61d77644/src/printer.js#L476-L500), a [bit field](https://en.wikipedia.org/wiki/Bit_field) can be used to store whatever children exist in an element. This will correspond to one byte and map to the different values of `content`: `TEXT`, `WHITESPACE`, `REFERENCE`, `CDATA`, `COMMENT`, `PI`, `ELEMENT`.
- `AttributeValue` will be renamed to `Literal` since the XML standard considers literal data to be ["any quoted string"](https://www.w3.org/TR/xml/#d0e888) and can represent internal entities, attributes, and external identifiers (`DocType::external_id`).
- `Element::span()` will return the span corresponding to the text directly between the start and end tags of that element, so that [embedded text can be formatted with specific parsers](https://github.com/prettier/plugin-xml/blob/9f24f1f59fcc8c42d1cd6cee86092bbc61d77644/src/embed.js).
- [Names](https://www.w3.org/TR/xml/#NT-Names) (e.g. `html:table`) are parsed with XML rules. The first character must be a [`NameStartChar`](https://www.w3.org/TR/xml/#NT-NameStartChar) and the following characters must be a [`NameChar`](https://www.w3.org/TR/xml/#NT-NameChar). Per [Common Syntactic Constructs](https://www.w3.org/TR/xml/#sec-common-syn), if a colon separates a name, it will denote the separator between the namespace and the local name.
- [XML Whitespace](https://www.w3.org/TR/xml/#white) is defined as `0x20`, `0x09`, `0x0d`, `0x0a`, unlike WHATWG, which also includes U+000C (Form Feed).

## Additional errors

- `MismatchedEndTag`: Unlike `oxc-htmlish-parser`, a mismatched end tag is an error since XML claims ["the end of every element that begins with a start-tag MUST be marked by an end-tag containing a name that echoes the element's type as given in the start-tag."](https://www.w3.org/TR/xml/#sec-starttags)
- `InvalidAttribute`: attribute without quotes, without a corresponding value, contains `<`. This will also error when there is no whitespace separating attributes, which is a divergence from Prettier.
- `InvalidName`: a character follows a `Name` that isn't `>`, whitespace, or another `NameChar`
- `MissingRoot`/`MultipleRoots`: there must be exactly one element that is the [root](https://www.w3.org/TR/xml/#dt-root)
- `UnclosedElement` - In HTML, this is not an error `<br>`, but it is required in XML.
- `UnterminatedProcessingInstruction`
- `MisplacedXmlDeclaration`: [XML declaration is not at offset 0](https://www.w3.org/TR/xml/#sec-prolog-dtd).
- `MisplacedDocType`: [Doctype must appear before the first element](https://www.w3.org/TR/xml/#sec-prolog-dtd), and there can only be at most one.
- `InvalidDocType`: Doctype has something other than a `Doctype::name`, `Doctype::external_id` and `Doctype::internal_subset`.
- `InvalidReference`: "&" does not denote the start of either [a CharRef or EntityRef](https://www.w3.org/TR/xml/#NT-Reference). Per the spec, the [literal character "&"](https://www.w3.org/TR/xml/#syntax) must always be escaped by either an entity or `&amp`.
- `UnexpectedText` - Text can only appear as content; if it exists at the document level, that is an error.

## Tests

### [`prettier/plugin-xml`](https://github.com/prettier/plugin-xml)

- [tests/fixtures/xml/fixture.xml](./tests/fixtures/xml/fixture.xml) - [prettier/plugin-xml/test/fixture.xml](https://github.com/prettier/plugin-xml/blob/63fd7278773b0d96b019e344bda685acb1b3ed79/test/fixture.xml)

### [`SAP/app-studio-toolkit`](https://github.com/SAP/app-studio-toolkit)

- [tests/fixtures/xml/xml-tools-invalid-attributes.xml](./tests/fixtures/xml/xml-tools-invalid-attributes.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/invalid/attributes/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/invalid/attributes/input.xml)
- [tests/fixtures/xml/xml-tools-invalid-element-closing-name.xml](./tests/fixtures/xml/xml-tools-invalid-element-closing-name.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/invalid/element-closing-name/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/invalid/element-closing-name/input.xml)
- [tests/fixtures/xml/xml-tools-smoke-catalog.xml](./tests/fixtures/xml/xml-tools-smoke-catalog.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/parser-smoke-spec.js](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/parser-smoke-spec.js#L16)
- [tests/fixtures/xml/xml-tools-valid-attributes.xml](./tests/fixtures/xml/xml-tools-valid-attributes.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/attributes/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/attributes/input.xml)
- [tests/fixtures/xml/xml-tools-valid-cdata.xml](./tests/fixtures/xml/xml-tools-valid-cdata.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/cdata/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/cdata/input.xml)
- [tests/fixtures/xml/xml-tools-valid-comments.xml](./tests/fixtures/xml/xml-tools-valid-comments.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/comments/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/comments/input.xml)
- [tests/fixtures/xml/xml-tools-valid-complex-contents.xml](./tests/fixtures/xml/xml-tools-valid-complex-contents.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/complex-contents/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/complex-contents/input.xml)
- [tests/fixtures/xml/xml-tools-valid-doc-type-public.xml](./tests/fixtures/xml/xml-tools-valid-doc-type-public.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/doc-type-public/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/doc-type-public/input.xml)
- [tests/fixtures/xml/xml-tools-valid-doc-type-system.xml](./tests/fixtures/xml/xml-tools-valid-doc-type-system.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/doc-type-system/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/doc-type-system/input.xml)
- [tests/fixtures/xml/xml-tools-valid-elements-short-form.xml](./tests/fixtures/xml/xml-tools-valid-elements-short-form.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/elements-short-form/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/elements-short-form/input.xml)
- [tests/fixtures/xml/xml-tools-valid-elements.xml](./tests/fixtures/xml/xml-tools-valid-elements.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/elements/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/elements/input.xml)
- [tests/fixtures/xml/xml-tools-valid-entity-char-ref.xml](./tests/fixtures/xml/xml-tools-valid-entity-char-ref.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/entity-char-ref/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/entity-char-ref/input.xml)
- [tests/fixtures/xml/xml-tools-valid-multi-line-comments.xml](./tests/fixtures/xml/xml-tools-valid-multi-line-comments.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/multi-line-comments/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/multi-line-comments/input.xml)
- [tests/fixtures/xml/xml-tools-valid-namespaces.xml](./tests/fixtures/xml/xml-tools-valid-namespaces.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/namespaces/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/namespaces/input.xml)
- [tests/fixtures/xml/xml-tools-valid-processing-instruction.xml](./tests/fixtures/xml/xml-tools-valid-processing-instruction.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/processing-instruction/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/processing-instruction/input.xml)
- [tests/fixtures/xml/xml-tools-valid-prolog.xml](./tests/fixtures/xml/xml-tools-valid-prolog.xml) - [SAP/app-studio-toolkit/projects/xml-tools/packages/parser/test/snapshots/valid/prolog/input.xml](https://github.com/SAP/app-studio-toolkit/blob/ce936ed29d0ff296a6742019765d9ee0c11d6060/projects/xml-tools/packages/parser/test/snapshots/valid/prolog/input.xml)

### [`kornelski/xml-rs`](https://github.com/kornelski/xml-rs)

- [tests/fixtures/xml/xml-rs-sample-1.xml](./tests/fixtures/xml/xml-rs-sample-1.xml) - [kornelski/xml-rs/tests/documents/sample_1.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_1.xml)
- [tests/fixtures/xml/xml-rs-sample-2.xml](./tests/fixtures/xml/xml-rs-sample-2.xml) - [kornelski/xml-rs/tests/documents/sample_2.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_2.xml)
- [tests/fixtures/xml/xml-rs-sample-3.xml](./tests/fixtures/xml/xml-rs-sample-3.xml) - [kornelski/xml-rs/tests/documents/sample_3.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_3.xml)
- [tests/fixtures/xml/xml-rs-sample-4.xml](./tests/fixtures/xml/xml-rs-sample-4.xml) - [kornelski/xml-rs/tests/documents/sample_4.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_4.xml)
- [tests/fixtures/xml/xml-rs-sample-5.xml](./tests/fixtures/xml/xml-rs-sample-5.xml) - [kornelski/xml-rs/tests/documents/sample_5.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_5.xml)
- [tests/fixtures/xml/xml-rs-sample-6.xml](./tests/fixtures/xml/xml-rs-sample-6.xml) - [kornelski/xml-rs/tests/documents/sample_6.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_6.xml)
- [tests/fixtures/xml/xml-rs-sample-7.xml](./tests/fixtures/xml/xml-rs-sample-7.xml) - [kornelski/xml-rs/tests/documents/sample_7.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_7.xml)
- [tests/fixtures/xml/xml-rs-sample-8.xml](./tests/fixtures/xml/xml-rs-sample-8.xml) - [kornelski/xml-rs/tests/documents/sample_8.xml](https://github.com/kornelski/xml-rs/blob/45504757c87d47b094d798d1374bd7c8ce7f524c/tests/documents/sample_8.xml)

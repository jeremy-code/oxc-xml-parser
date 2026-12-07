# Divergences from the oracle

The oracle and its norm are AGENTS.md's "The one rule": `@xml-tools/parser` 1.0.11 (through `@prettier/plugin-xml`'s `simplifyCST`),
judged against [XML 1.0](https://www.w3.org/TR/xml/) (Fifth Edition) well-formedness as `xmllint` reads it.

Each entry is a place where we deliberately do not read as the oracle does: its heading names the concern, `Ours:` says what we do,
and the rest what the oracle does and why, with the input that shows it.
`decided by:` names the step of AGENTS.md's "Deciding a difference" that settled it.
`fixture:` names the fixtures under `crates/oxc_xml_parser/tests/fixtures/xml/` that pin it.
`runner:` names the exemption `tasks/differential/src/oracle.ts` makes (a shape in the input, and the mismatch kinds it covers:
`tree`, `ours-accepts`, `ours-rejects` against the oracle; `norm-rejects`, `norm-accepts` against the norm).
`cargo test` checks these lines (`tests/divergences.rs`).
The keeps that were weighed close the file.

## Parsed: the oracle rejects or misreads it

### Names

Ours: names follow XML 1.0 (Fifth Edition) `NameStartChar` and `NameChar`, so `<é>`, `<日本>` and `ñ:ü='1'` parse.
The oracle's `NameStartChar` fragment writes ranges `\\u2070-\\u218F` without brackets, so they are treated as literal sequences. Only ASCII letters, `_` and `:` start a name; `<é/>` is a lexer error. The same regex is used for entities and processing instruction,
so `&é;` and `<?é x?>` fail, and a PI target like `tar日get` splits as target `tar` and data `日get`.
`decided by: 2`
`fixture: non-ascii-names.xml`
`runner: non-ascii-names`

### Hexadecimal character references

Ours: `&#x[0-9a-fA-F]+;` is one `Reference`, and `&#x41 ` (no `;`) is `InvalidReference`.
The oracle's `CharRef` pattern is `&#\d+;|&#x[a-fA-F0-9]`: one hex digit and no `;`, so `&#x1F;` lexes as `&#x1` and the text `F;`
(a printer would then space the pieces), and `&#x41 ` is accepted as `&#x4` and the text `1 `. The norm rejects the second.
`decided by: 2 for the first, 4 for the second`
`fixture: references.xml`, `fixture: error-hex-reference-without-semicolon.xml`
`runner: hex-character-reference`

### A lone CR is whitespace

Ours: space, tab, LF and CR are XML whitespace, including a CR with no LF after it.
The oracle's `SEA_WS` is ` |\t|\n|\r\n` (i.e. a carriage return must precede a newline), so a lone CR is text: `\r<a/>` fails ("redundant input") and `<a/>\r` fails the same way.
The norm treats CR as whitespace (it is normalized to LF before parsing).
`decided by: 2`
`fixture: lone-cr-outside-root.xml`, `fixture: crlf.xml`
`runner: lone-cr`

### Line breaks in comments, CDATA sections and processing instructions

Ours: a processing instruction runs to the first `?>` across lines, and comments and CDATA sections run to their closers, whatever they hold.
The oracle's processing instruction pattern is `<\?Name.*\?>`, and `.` does not match a line break in JavaScript without the `dotAll` flag: any LF, CR, U+2028 or U+2029 in it is an error.
Its comment and CDATA patterns are `(.|\r?\n)*?`, which allow LF and CRLF but not a lone CR, U+2028 or U+2029: this comment does not lex,
and the generic `<!.*?>` rule then drops a piece of it or the lexer fails.
The oracle then reads the rest: a comment with a lone CR that we read to its closer can swallow a root element that the oracle reads, so we reject what it accepts.
`decided by: 2`
`fixture: processing-instructions.xml`, `fixture: markup-line-breaks.xml`
`runner: line-breaks-in-markup`

### Several processing instructions on one line

Ours: a processing instruction ends at the first `?>`.
The oracle's `.*` is greedy, so on one line it runs to the last `?>`: `<?a b?><?c d?>` is one instruction with the data `b?><?c d`,
and `<?x?><a/><?y?>` is one instruction with no root element after it.
`decided by: 2`
`fixture: processing-instructions-one-line.xml`
`runner: greedy-processing-instruction`

### Internal DTD subset

Ours: `<!DOCTYPE a [ ... ]>` parses; the subset is one opaque span, never parsed, and the scan skips `]` inside literals, comments and
processing instructions. (So a subset the norm finds invalid is accepted too; we read no DTD.)
The oracle has no token for `[` in a DOCTYPE and fails at it.
`decided by: 3`
`fixture: doctype-internal-subset.xml`, `fixture: doctype-empty-subset.xml`
`runner: internal-dtd-subset`

### `<` in a DOCTYPE literal

Ours: a `SYSTEM` or `PUBLIC` literal runs to the next matching quote, so `SYSTEM "a<b.dtd"` parses.
The oracle reads literals with the attribute value token `"[^<"]*"`, which forbids `<`; XML allows it in a system literal.
`decided by: 2`
`fixture: doctype-literal-less-than.xml`
`runner: less-than-in-doctype-literal`

## Rejected: the oracle accepts or drops it

### Other declarations

Ours: any `<!...>` other than a comment, a DOCTYPE, or CDATA inside an element is `UnexpectedDeclaration`.
The oracle's `<!.*?>` rule skips it silently, so `<!ELEMENT a (b)>` outside a DOCTYPE is dropped from the tree, and a printer would delete source.
It also swallows an unterminated comment or CDATA section up to the next `>` on the line.
`decided by: 1`
`fixture: error-unexpected-declaration.xml`
`runner: other-declarations`

### Mismatched end tags

Ours: `<a></b>` is `MismatchedEndTag`. The oracle never compares the end name.
`decided by: 4`
`fixture: error-mismatched-end-tag.xml`
`runner: mismatched-end-tag`

### Attributes without separating whitespace

Ours: `<a b="1"c="2">` is `InvalidAttribute`. The oracle skips whitespace between attributes, so it never notices it is missing.
`decided by: 4`
`fixture: error-attributes-without-whitespace.xml`
`runner: attributes-without-whitespace`

### `DOCTYPE` without separating whitespace

Ours: `<!DOCTYPEdoc>` is `UnexpectedDeclaration`: the keyword must be followed by whitespace, as in `<!DOCTYPE doc>`.
The oracle skips whitespace between tokens, so it never notices it is missing and reads a DOCTYPE named `doc`; a printer then writes `<!DOCTYPE doc>`,
which repairs a malformed document silently. The norm rejects it (libxml2 2.15: `Space required after 'DOCTYPE'`; its `errors/doctype2.xml`).
`decided by: 4`
`fixture: error-doctype-keyword-without-space.xml`
`runner: doctype-keyword-without-space`

### `SYSTEM` and `PUBLIC` without separating whitespace

Ours: `<!DOCTYPE a SYSTEM"x">` is an `InvalidDoctype` because the external identifier keyword must be separated from its literal. This is also true for `PUBLIC"x""y"`.
The oracle skips whitespace between tokens and reads a system identifier, so a printer inserts the missing space and repairs the input.
The norm rejects it (`xmllint`: `Space required after 'SYSTEM'`, `Space required after 'PUBLIC'`, `Space required after the Public Identifier`).
`decided by: 2`
`fixture: error-doctype-external-id-without-whitespace.xml`
`runner: doctype-external-id-without-whitespace`

## Kept: the oracle over the norm

Not divergences: places where the oracle reads against the norm and we keep its reading, recorded so that they are not reopened.

### Whitespace after `<` and `</`

`< a>` and `</ a>` are well-formedness errors. The oracle skips the whitespace and a printer writes `<a>`, except inside a `prettier-ignore-start`
range, where the source is re-emitted as written (`fixture.xml` has `<   ignored   />` there); rejecting it would make the range, the user's
"leave this alone", a parse error. Whitespace is accepted only between `<` or `</` and the name: `< /a>`, `<a>< ` and `</ >` stay errors,
as in the oracle. The name span is the name, so `start_tag` and `end_tag` may start before it. The `xmlWhitespaceSensitivity` option
has no effect in this case; whitespace inside a tag is never treated as significant.
`decided by: 4`
`fixture: whitespace-after-open.xml`, `fixture: whitespace-after-slash-open.xml`, `fixture: fixture.xml`
`runner: whitespace-in-tags`

### Duplicate attributes

`<a b="1" b="2">` is a well-formedness error; both attributes are kept, in order.
`decided by: 4`
`fixture: kept.xml`
`runner: duplicate-attributes`

### `]]>` in text

`]]>` outside a CDATA section is a well-formedness error; it is text.
`decided by: 4`
`fixture: kept.xml`
`runner: cdata-end-in-text`

### `--` in a comment

`<!-- a -- b -->` and `<!--c--->` (a comment ending in `-`) are errors in the norm; the comment content is the raw span.
`decided by: 4`
`fixture: kept.xml`
`runner: comment-double-hyphen`

### Characters outside XML's `Char`

Control characters such as U+0001 and U+FFFE, and character references to them (`&#0;`, `&#xB;`), are errors in the norm.
(`xmllint` also stops reading at a U+0000 without reporting anything, so a NUL after the root passes it; we reject that as text outside the root.)
`decided by: 4`
`fixture: kept.xml`
`runner: characters-outside-char`

### A processing instruction target spelled `xml`

`<?XML x?>` and `<?xml?>` are reserved in the norm. Only `<?xml` followed by whitespace at offset 0 is the XML declaration; others are instructions.
`decided by: 4`
`fixture: kept.xml`
`runner: processing-instruction-target-xml`

### A processing instruction target not followed by whitespace

`<?pi$data?>` and `<?x??>` are errors in the norm (the target needs whitespace before its data). Like the oracle, the target ends at the first
character that is no name character, and the rest, up to the first `?>`, is data.
`decided by: 4`
`fixture: kept.xml`
`runner: processing-instruction-target-delimiter`

### `&` in an attribute value

`c="&"` is an error in the norm, and so is a malformed reference in a value (`c="&#5~0;"`, `c="&#x006G;"`, `c="&#51);"`). Attribute values are never validated beyond `<`;
references are not checked in them (outside them a `&` that starts no reference is an error).
`decided by: 4`
`fixture: kept.xml`, `fixture: kept-malformed-reference-in-attribute.xml`
`runner: ampersand-in-attribute-value`

### XML declaration contents

The pseudo-attributes are not validated: any names, any order, any values (`standalone="maybe"`, an `extra`, a missing `version`, an `encoding` no reader supports; the input is UTF-8 text).
`decided by: 4`
`fixture: kept.xml`, `fixture: xml-tools-valid-complex-contents.xml`
`runner: xml-declaration-contents`

### Characters in a `PUBLIC` literal

`PUBLIC "café"` has characters outside `PubidChar`; the literal is the raw span.
`decided by: 4`
`fixture: kept.xml`
`runner: public-literal-characters`

### Byte order mark

The norm reads a leading U+FEFF; we do not, and neither does the oracle. oxfmt strips it first, so one that reaches the parser is `UnexpectedText`.
`decided by: 4`
`fixture: error-byte-order-mark.xml`
`runner: byte-order-mark`

### Content after the root, after an earlier namespace error (libxml2 2.14+)

The norm from libxml2 2.14 on skips its "Extra content at the end of the document" check once any error was recorded.
Namespace errors (`<a:b/>` with `a` undeclared, a name like `a:b:c`, a PI target with a colon) and undeclared entities (`&e;`) are recorded
but are not the `parser error` lines the norm counts, so `<a:b/>text` is accepted. We and the oracle reject the text; 2.9 rejects it too.
Only a norm of 2.14 or later is exempted.
`decided by: 4`
`runner: error-hides-tail`

### A carriage return in a start tag with a malformed name (libxml2 2.14+)

libxml2 2.15 reports `<a:b:c\r\n></a:b:c>` as an opening and ending tag mismatch, despite accepting it with `\n` or a space.
This is also true for any `QName`: a leading colon (`<:c\r\na="1"></:c>`) or a trailing one (`<a:\r\nb="1"></a:>`).
We and the oracle read the tag as well-formed. Only a norm of 2.14 or later is exempted.
`decided by: 4`
`runner: start-tag-cr-mismatch`

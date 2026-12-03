# W3C XML Conformance Test Suite

`xmlts20031210.zip` (the `xmlconf` directory: 2,163 cases from Sun, James Clark's xmltest, OASIS/NIST, IBM, Fuji Xerox, Richard Tobin's
errata and namespace sets) read against the parser, the oracle and the norm.

```sh
just conformance /path/to/xmlconf       # = XMLCONF=... node tasks/differential/conformance.ts --check
XMLCONF=... node tasks/differential/conformance.ts --update   # after a deliberate change, then review the diff
XMLCONF=... node tasks/differential/conformance.ts --rows rows.json
```

The suite is not vendored. Its parts carry different licences (James Clark's xmltest may not be redistributed outside his zip; Sun's is
"All Rights Reserved"), so a copy is read from `XMLCONF`. What is vendored is our own fixtures, written for what the suite probes.

## How a case is judged

We parse the document and nothing else: no DTD (the internal subset is one opaque span, an external one is never read), no entity
expansion, UTF-8 only. So `valid` and `invalid` (well-formed but not valid) cases must be accepted and `not-wf` cases rejected, and
what needs more than the document is skipped, with its reason:

| skipped | cases | why |
| --- | --- | --- |
| `xml-1.1` | 273 | `VERSION` or `RECOMMENDATION` says 1.1; we read XML 1.0, fifth edition |
| `encoding` | 47 | not UTF-8 text (UTF-16, ISO-8859-x, Shift_JIS, EUC-JP), or non-ASCII text declared as another encoding |
| `error` | 24 | `TYPE="error"`: the suite leaves the outcome to the reader |

## Result (1,819 judged cases)

- **603 `valid`/`invalid` cases: all accepted.** Where the oracle accepts too (249 documents) the trees are equal, quirks aside.
- **1,216 `not-wf` cases: 309 rejected, 907 accepted.** Every acceptance has a reason, listed per case in
  `tasks/differential/conformance.expected.json`, and `--check` fails on a new one or a stale one:

| reason | cases | decision |
| --- | --- | --- |
| `dtd` | 743 | Non-goal. What a DTD (internal or external) gets wrong is not seen. Counted only when the document is still well-formed without its DOCTYPE |
| `namespaces` | 21 | Non-goal. Names with colons are read as written |
| `entity-declared` | 2 | Non-goal. References are never validated or expanded |
| `characters-outside-char` | 53 | DIVERGENCES.md, Kept |
| `xml-declaration-contents` | 42 | Kept |
| `ampersand-in-attribute-value` | 12 | Kept (now also malformed references: `&#5~0;`) |
| `processing-instruction-target-xml` | 10 | Kept |
| `comment-double-hyphen` | 7 | Kept |
| `cdata-end-in-text` | 7 | Kept |
| `duplicate-attributes` | 4 | Kept |
| `whitespace-in-tags` | 4 | Kept (`< doc>`, `</ doc>`) |
| `processing-instruction-target-delimiter` | 2 | Kept |

- **No deviation is unexplained, and the differential finds nothing unexplained** on any of the 1,819 documents: every mismatch with the
  oracle or the norm is covered by a quirk that names its kind.
- The cases the suite calls not well-formed and we reject (309) are the parser-level ones: names, tags, attributes, references, comments,
  CDATA, processing instructions, the XML declaration's syntax, misplaced DOCTYPE and multiple roots.

## What it changed

- The `ampersand-in-attribute-value` quirk matched any `&...;` as a reference, hiding `&#5~0;`, `&#x006G;`, `&#56.0;` and `&#51);` in a
  value. It now matches real references only, and DIVERGENCES.md says so.
- New fixtures: `names-colons`, `cdata-brackets`, `comments-hyphens`, `processing-instruction-data`, `attribute-values`,
  `references-boundaries`, `doctype-subset-edges`, `kept-malformed-reference-in-attribute`, and error fixtures for malformed references in
  text, multiple roots, text after the root, unterminated comment and CDATA, a missing root, an attribute without a value and crossed elements.

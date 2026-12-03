# Formatter adequacy (milestone 5)

Question: does the AST plus the source text carry everything `@prettier/plugin-xml` 3.4.2's printer reads?

Method (`tasks/differential/m5.ts`, `rebuild.ts`): `ast-batch` dumps our AST (spans and facts, nothing else). `rebuild.ts` turns it and the
source into the tree the plugin's printer reads (its `simplifyCST` shape, with Chevrotain locations). The plugin's own printer then prints
that tree under 15 option sets (all eight options, alone and combined), and the output is compared with the plugin on its own parse.
Inputs: every fixture, generated documents where both parsers agree on the tree, and printer-shaped documents (`genfmt.ts`: blank-line
gaps, fill text, `xml:space`, `xsl:text`, `<script>`/`<style>`, prettier-ignore ranges, CDATA, quotes both ways).
`just formatter [count] [seed] [printer-shaped]`.

Result: no new AST fact was needed. Every mismatch fell in one of the two groups below.

## Formatter decisions (made from the source text, not stored in the AST)

- **Prettier normalises line endings first.** Every CR and CRLF becomes LF before a parser sees the text, so a formatter built on this parser
  never meets a lone CR. (`<b>\r</b>` was the first mismatch: the plugin saw `\n`.) The parser still reads CR as the differential requires.
- **A Text node is two oracle tokens.** Leading `( |\t|\n|\r\n)+` is `SEA_WS`, the rest `TEXT` (it keeps its trailing whitespace). Only
  `TEXT` is printed in ignore mode and only `TEXT` has the line span the blank-line rule uses. Derived from `Text`'s span, no extra field.
- **`<?xml` takes one whitespace character with it** (`XMLDeclOpen` is `<?xml[ \t\r\n]`); the formatter reads it from the source.
- `SYSTEM`/`PUBLIC`/`<!DOCTYPE` are upper case only in both parsers, so they are written rather than stored. `EQUALS` is always `=`.
- CDATA, `xsl:text`, `xml:space="preserve"` and ignore ranges switch the ignore branch off exactly as in the plugin. They need
  `Element::kinds`, the attributes and the comment contents, all present.

## Open question 4: `Whitespace::BlankLine` against `startLine - previous endLine >= 2`

Resolved: they agree, with two readings the printer must keep.

- Between fragments A and B (fragments are children except whitespace-only text), the blank line is `B.leading == BlankLine` when B is
  text, else the `leading` of the whitespace-only text between them.
- **When A is text there is never a blank line.** The oracle's `TEXT` token swallows its trailing whitespace, so it ends on the line B
  starts or one before. `Text::trailing` is therefore not read by this rule; it stays in the AST only if a later use needs it.

`tasks/differential/blank.ts` checks this on the AST facts alone against the plugin's own token lines: 0 disagreements in about 12,000
sibling pairs (about 2,000 blank). Elements with CDATA are out of scope because the plugin never takes the ignore branch there.

## Printed output that differs on purpose

Three fixtures print differently from the plugin; each is a consequence of a decided divergence (`CONSEQUENCES` in `m5.ts`, which
fails if one stops differing):

| fixture | plugin prints | we would print | decided by |
| --- | --- | --- | --- |
| `processing-instructions-one-line.xml` | `<?a b?><?c d?>` on one line (one greedy token) | two instructions, two lines | `greedy-processing-instruction` |
| `references.xml` (ignore) | `&#x1 F;` (reference `&#x1`, text `F;`) | `&#x1F;` | `hex-character-reference` |
| `kept.xml` (ignore) | both of the above | | both |


## Still open

- The plugin's own eleven option sets and its snapshot file are not in the npm package. The 15 sets here cover every option; if the
  repository's `test/` directory is ever vendored, add its sets to `OPTION_SETS` and its inputs to the fixtures.
- The printer is the plugin's. Nothing here writes a printer in Rust; this shows the facts are enough, not that a port is trivial.

# AGENTS.md - AI Assistant Guide for oxc-xml-parser

A loose, span-faithful XML parser producing a typed, arena-allocated AST.
It is the parsing layer for a future oxfmt XML formatter, which must print the same output as `@prettier/plugin-xml`.
The full design is the design document this repository was scaffolded from; this file carries the rules that decide behavior.

**Status:** milestone 4: the parser reads all XML markup, and the differential harness (`tasks/differential`) runs it against the oracle and the norm. The formatter-adequacy check (milestone 5, `FORMATTER.md`) shows the AST plus the source is enough for the plugin's printer.

## The one rule

Parse behavior targets the oracle, judged against the norm.

|  | Oracle (the tree compared) | Norm (what reads the document; "without an error" means it reports none) |
| --- | --- | --- |
| xml | `@xml-tools/parser` 1.0.11, through `@prettier/plugin-xml`'s `simplifyCST` | XML 1.0 (Fifth Edition) well-formedness, as `xmllint` (libxml2) reads it; `NORM=saxes` selects the npm-only reader. `saxes` is lax where the spec is not (it accepts `<!DOCTYPE a PUBLIC "x">` without its system literal), hence the default |

- Versions follow `@prettier/plugin-xml` 3.4.2, which depends on `@xml-tools/parser` ^1.0.11.
- Non-goals: validation (DTDs, namespaces, schemas), entity expansion or decoding, error recovery, formatting policy,
  embedded languages, and a leading byte order mark (callers strip it; one that reaches the parser is `UnexpectedText`).
- The first error stops the parse; there is no partial tree.
- No `unsafe`, no panics on any input, and no recursion that deep nesting can overflow (an explicit stack of open elements).

## Deciding a difference

Check each claim with `just probe <source>` and decide in order; the first step that applies settles it.

1. Would a printer working from the oracle's reading change or drop what the norm reads? Follow the norm.
2. Does the oracle deviate from the norm by accident, with an unambiguous reading under the norm? Drop it.
3. Does the norm read the input without an error where the oracle reports one? Parse it as the norm reads it.
4. Otherwise a reading already followed wins, and a shape that would let a printer alter what the user wrote stays an error.
   Broken element structure is an error.

When unsure, keep the oracle's reading: a drop needs grounds.
Every drop is an entry in `DIVERGENCES.md` naming its deciding step (`decided by:`), its fixtures (`fixture:`)
and, if the differential generates the shape, its exemption in `tasks/differential/oracle.ts` (`runner:`).
`cargo test` holds the file to this (`tests/divergences.rs`).

### Bumping the oracle

1. Bump `tasks/differential/package.json` (exact versions, excluded from Renovate) and the table above.
2. Run `just differential` over several seeds and `just differential-files` on local repos, with `NO_QUIRKS=1` too.
3. A quirk that no longer fires is an entry to re-decide: delete it when the oracle now reads as we do.

## Layout

- `crates/oxc_xml_parser`: the crate (directory `oxc_xml_parser` as in `oxc_htmlish_parser`, package `oxc-xml-parser`). `ast.rs`, `diagnostic.rs`, `span.rs`, `utils.rs`, `parser/`.
  Errors are reported with the free functions in `parser/error.rs` (`return error(kind, span)`, as in `oxc_htmlish_parser`); the builder's
  methods never construct a `Diagnostic` themselves, and a scan that can only fail by running off the end returns `Option`, so the construct that
  called it names the "unterminated" error once.
- `crates/oxc_xml_parser/tests/fixtures/<variant>/`: fixtures by XML variant (`xml/` today; `xhtml/`, `xsd/` and others get a directory of their own,
  with a `glob!` in `tests/ast.rs`). Names in `xml/`: `xml-tools-*` come from `@xml-tools/parser`'s own tests (SAP/app-studio-toolkit,
  `projects/xml-tools/packages/parser/test`, v1.0.12 whose `lib/` is identical to the 1.0.11 pin), `fixture*.xml` from `@prettier/plugin-xml`.
- `tasks/sig`: Rust; `sig-batch` prints our AST's structural signature, `ast-batch` the whole AST, both as JSON.
- `tasks/differential`: TypeScript run by Node >= 22.18 (`run.ts`, `probe.ts`, `compare.ts`, `oracle.ts`); `m5.ts`, `rebuild.ts`, `genfmt.ts` and `blank.ts` are the formatter adequacy check (`FORMATTER.md`); `conformance.ts` and `conformance.expected.json` read the W3C suite (`CONFORMANCE.md`).
- Conventions copied from `oxc-htmlish-parser`: workspace lints (`pedantic`, `nursery`, `-D warnings` in CI), `mod.rs` files,
  `print_stdout`/`print_stderr` opt-in (only `examples/parse.rs`), `.clippy.toml` bans on `HashMap` and allocating `str` helpers.

## Commands

`just test`, `just fmt`, `just probe <source>`, `just differential [count] [seed]`, `just differential-files <file>...`,
`just compare <rev> <file>...`, `just conformance <xmlconf>` (the W3C suite, `CONFORMANCE.md`), `just formatter [count] [seed] [printer-shaped]`, `just blank [count] [seed]`.

The differential needs `npm ci` in `tasks/differential`, `xmllint` (`libxml2-utils`) and Node >= 22.18. `SIG_BIN` points it at a prebuilt `sig-batch`; `SHRINK=0`, `NO_QUIRKS=1`, `ALL=1` and `ERRORS=1` change what it prints (see the header of `run.ts`).
A mismatch is a kind (`tree`, `ours-accepts`, `ours-rejects`, `norm-rejects`, `norm-accepts`); each kind in an input needs an exemption in `oracle.ts` naming it, and every exemption an entry in `DIVERGENCES.md`.

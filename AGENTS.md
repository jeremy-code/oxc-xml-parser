# AGENTS.md - AI Assistant Guide for oxc-xml-parser

A loose, span-faithful parser for XML, producing a typed AST.
It is the parsing layer for oxc's XML formatter (`oxc_formatter_xml`).

## The one rule

Parse behavior targets the oracle, judged against the norm.

|  | Oracle (the tree compared) | Norm (what reads the document; "without an error" means it reports none) |
| --- | --- | --- |
| xml | `@xml-tools/parser` 1.0.11, through `@prettier/plugin-xml`'s `simplifyCST` | XML 1.0 (Fifth Edition) well-formedness, as `xmllint` (libxml2) reads it; `NORM=saxes` selects the npm-only reader. `saxes` is lax where the spec is not (it accepts `<!DOCTYPE a PUBLIC "x">` without its system literal), hence the default |

- Versions follow `@prettier/plugin-xml` 3.4.2, which depends on `@xml-tools/parser` ^1.0.11.
- A fix on an oracle's `main` is followed only as a `DIVERGENCES.md` entry citing it.

## Deciding a difference

A difference is ours against the oracle, or the oracle against the norm where ours follows the oracle (a keep, once weighed).
It is never matched by reflex.
Check every claim with `just probe <source>` (ours, the oracle, the norm's errors, Prettier's output at the pin),
and back the entry with what it prints.
Only a difference a printer could carry into its output is a reading to decide;
one in how the AST holds a part printed as written (a node kind, a dropped part kept as text) is recorded as `representation`.
Decide a reading in order; the first step that applies settles it:

1. Would a printer working from the oracle's reading change what the norm reads? Follow the norm.
   - What the norm reads is its tokens (tags, comments, text, attributes), always.
     Whitespace a printer adds or removes is the formatter's to judge (its whitespace rules), not a reading.
2. Does the oracle deviate from the norm by accident? Drop it.
   - Intent is backed by a test, a declared table entry, an issue or explicit code: keep.
   - Accident is a by-product of the machinery (a lookup that misses, a token left on a stack, a branch the norm has and the oracle lacks)
     with an unambiguous reading under the norm.
3. Does the norm read the input without an error, where the oracle reports one? Parse it, as the norm reads it.
   - An error is safe (the input is left as written), but a gap.
     Leaving one needs an entry for its cost: a rare shape, and a branch to read it.
4. Otherwise a reading already followed wins, and a shape that would let a printer alter what the user wrote stays an error.
   Broken element structure is an error.

When unsure which step applies, keep the oracle's reading: a drop needs grounds, a keep does not.

Every drop is an entry in `DIVERGENCES.md` naming the deciding step (`decided by:`), its fixtures (`fixture:`)
and (if the differential generates the shape) its `quirks` exemption in `tasks/differential/src/oracle.ts` (`runner:`).
`decided by:` is the step that settled the reading, or `representation`; a step 3 parse that keeps as text what the norm drops is `3, representation`.
A keep that was weighed goes in its last section, with the step that kept it, so that it is not reopened.
`cargo test` holds the file to this (`tests/divergences.rs`): the lines, the fixtures they name, the runner names against the quirks,
and every `DIVERGENCES.md#slug` the sources cite.
A gap left for its cost (step 3) is an entry in "Rejected" too (`decided by: 3, cost`, its fixture the input that errors);
one not parsed yet is in "The one rule" and the differential's `pending`.

### Bumping the oracles

Prettier's pin moves the oracle: `@xml-tools/parser` is the version `@prettier/plugin-xml` depends on (its `package.json`).

1. Bump `tasks/differential/package.json` (exact versions, excluded from Renovate) and the table above.
2. Run `just differential` over several seeds and `just differential-files` on local repos, with `NO_QUIRKS=1` too.
3. A quirk that no longer fires is an entry to re-decide: delete it when the oracle now reads as we do.

## Scope

- No cooked values: spans into the original source; entities are never decoded.
- Facts that need no formatting option belong here (whitespace around text, how a tag was written);
  formatter policy (CSS display, whitespace sensitivity) does not.
- No dependency on `oxc_parser`.

## Testing

| Command | Covers |
| --- | --- |
| `cargo test` | error table (`src/parser/mod.rs`), AST snapshots + invariants (`tests/ast.rs`, `tests/check`), `DIVERGENCES.md` against what it names (`tests/divergences.rs`) |
| `just probe <source>` | one input through every reader: ours (normalized, and raw where it differs), the oracle, the norm, Prettier at the pin |
| `cargo insta review` | accept snapshot changes after an intentional AST change |
| `just differential [count] [seed]` | structural fuzz against the oracle (`@prettier/plugin-xml`) |
| `just differential-files <file>...` | the same comparison on real files |
| `just compare <rev> <file>...` | this tree against `<rev>` on real files: what now fails, parses, or reads differently |

First run: `npm i` in `tasks/differential`.
CI (`.github/workflows`) runs check, test, clippy and doc, and `differential.yml` the fuzz for XML over seeds 0 to 2.

- `tests/fixtures/xml/*` parse as XML; one compact tree per fixture.
- Add a fixture when a change touches structure or facts.
- The differential compares a signature (`tasks/sig/src/main.rs`, mirrored in `tasks/differential/src/oracle.ts`);
  what it generates and fails on is in `run.ts`'s header.
  `NO_QUIRKS=1` shows exempted mismatches, `ALL=1` every failure, `ERRORS=1` the error messages by count.
- Before committing a change to how a shape is read, run `compare` (`--list <file>` for large corpora) on local repos:
  a file that parsed and now fails is a regression to explain.

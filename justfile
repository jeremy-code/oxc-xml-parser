# oxc-xml-parser tasks. Run `just` (or `just --list`) to see all recipes.

# List available recipes
_default:
    @just --list

# Run the test suite
test:
    cargo test --all-features

# Format the codebase
fmt:
    cargo fmt

# Differential fuzz against the oracle (`@xml-tools/parser`).
# Requires `npm install` in tasks/differential once, and Node >= 22.18.
differential count="5000" seed="0":
    node tasks/differential/src/run.ts {{ count }} {{ seed }}

# One input through every reader: ours, the oracle, the norm, and Prettier with the plugin at the pin.
probe source:
    node tasks/differential/src/probe.ts {{ quote(source) }}

# The differential comparison on real files.
differential-files +files:
    node tasks/differential/src/run.ts --files {{ files }}

# What a parser change does to real files: this tree against `rev`, file by file.
compare rev +files:
    node tasks/differential/src/compare.ts {{ rev }} {{ files }}

# Formatter adequacy: the plugin's printer over our AST (rebuilt) against the plugin on its own parse. See FORMATTER.md.
formatter count="2000" seed="0" shaped="1500":
    cargo build -q -p sig
    node tasks/differential/src/m5.ts {{ count }} {{ seed }} {{ shaped }}

# Open question 4: the AST's blank-line facts against the plugin's `startLine - endLine >= 2` rule.
blank count="6000" seed="0":
    cargo build -q -p sig
    node tasks/differential/blank.ts {{ count }} {{ seed }}

# The W3C XML Conformance Test Suite (xmlts20031210.zip, its `xmlconf` directory) against the parser, oracle and norm. See CONFORMANCE.md.
conformance xmlconf:
    cargo build -q -p sig
    XMLCONF={{ xmlconf }} node tasks/differential/conformance.ts --check

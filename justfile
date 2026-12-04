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

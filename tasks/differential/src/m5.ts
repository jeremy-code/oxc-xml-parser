// Milestone 5: our AST, rebuilt into the plugin's tree and printed by the plugin's own printer, against the
// plugin on its own parse, over a set of option sets. Usage:
//   node m5.ts                 the fixtures (crates/oxc_xml_parser/tests/fixtures/xml/*.xml, parseable ones)
//   node m5.ts N SEED          also N generated documents per seed
import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { format } from "prettier";
import plugin from "@prettier/plugin-xml";
import { generate, rng } from "./gen.ts";
import { formatDocument } from "./genfmt.ts";
import { compare, ours as sigOurs } from "./oracle.ts";
import { rebuild } from "./rebuild.ts";
import { PARSER_DIR, ROOT_DIR } from "./constants.ts";

import type { Parser } from "prettier";

const bin = process.env.AST_BIN ?? resolve(ROOT_DIR, "target/debug/ast-batch");

export const OPTION_SETS: Record<string, Record<string, unknown>> = {
  default: {},
  "width-20": { printWidth: 20 },
  "width-120": { printWidth: 120 },
  "tab-4": { tabWidth: 4 },
  "bracket-same-line": { bracketSameLine: true },
  "single-attribute": { singleAttributePerLine: true },
  "no-self-closing-space": { xmlSelfClosingSpace: false },
  "sort-attributes": { xmlSortAttributesByKey: true },
  "quote-single": { xmlQuoteAttributes: "single" },
  "quote-double": { xmlQuoteAttributes: "double" },
  "whitespace-preserve": { xmlWhitespaceSensitivity: "preserve" },
  "whitespace-ignore": { xmlWhitespaceSensitivity: "ignore" },
  "ignore-width-40": { xmlWhitespaceSensitivity: "ignore", printWidth: 40 },
  "ignore-bracket-single": {
    xmlWhitespaceSensitivity: "ignore",
    bracketSameLine: true,
    singleAttributePerLine: true,
  },
  "preserve-sort-single-quote": {
    xmlWhitespaceSensitivity: "preserve",
    xmlSortAttributesByKey: true,
    xmlQuoteAttributes: "single",
  },
};

/**
 * Fixtures whose printed output differs on purpose: each is the formatter-side consequence of a decided parser
 * divergence (DIVERGENCES.md), recorded in FORMATTER.md. One that stops differing is an entry to delete.
 */
export const CONSEQUENCES: Record<string, string> = {
  "kept.xml": "greedy-processing-instruction, hex-character-reference",
  "references.xml": "hex-character-reference",
  "processing-instructions-one-line.xml": "greedy-processing-instruction",
};

export function astOf(sources: string[]): (Record<string, any> | string)[] {
  const out: (Record<string, any> | string)[] = [];
  for (let i = 0; i < sources.length; i += 500) {
    console.log(bin);
    const run = spawnSync(bin, [], {
      input: JSON.stringify(sources.slice(i, i + 500)),
      encoding: "utf8",
      maxBuffer: 1 << 30,
    });
    if (run.status !== 0) throw new Error(`ast-batch failed: ${run.stderr}`);
    out.push(...JSON.parse(run.stdout));
  }
  return out;
}

const ours = (source: string, ast: Record<string, any>) => ({
  ...plugin,
  parsers: {
    "xml-ours": {
      parse: () => rebuild(source, ast),
      astFormat: "xml",
      locStart: (n) => n.location.startOffset,
      locEnd: (n) => n.location.endOffset,
    } satisfies Parser,
  },
});

/** Prettier turns every CR and CRLF into LF before any parser sees the text (endOfLine is applied on output). */
export const normalizeEol = (text: string) => text.replace(/\r\n?/g, "\n");

async function run(
  source: string,
  options: Record<string, unknown>,
  ast: Record<string, any> | string,
) {
  let expected: string;
  try {
    expected = await format(source, {
      parser: "xml",
      plugins: [plugin],
      ...options,
    } as any);
  } catch (e) {
    return { kind: "oracle-rejects" as const };
  }
  if (typeof ast === "string")
    return { kind: "ours-rejects" as const, expected, detail: ast };
  let actual: string;
  try {
    actual = await format(source, {
      parser: "xml-ours",
      plugins: [ours(source, ast)],
      ...options,
    } as any);
  } catch (e) {
    return {
      kind: "printer-throws" as const,
      expected,
      detail: String((e as Error).stack),
    };
  }
  return actual === expected ?
      { kind: "same" as const }
    : { kind: "differs" as const, expected, actual };
}

export async function check(
  sources: Record<string, string>,
  sets = OPTION_SETS,
) {
  const names = Object.keys(sources);
  sources = Object.fromEntries(names.map((n) => [n, normalizeEol(sources[n])]));
  const asts = astOf(names.map((n) => sources[n]));
  const tally: Record<string, number> = {};
  const failures: string[] = [];
  for (const [i, name] of names.entries()) {
    for (const [setName, options] of Object.entries(sets)) {
      const result = await run(sources[name], options, asts[i]);
      tally[result.kind] = (tally[result.kind] ?? 0) + 1;
      if (result.kind === "differs" || result.kind === "printer-throws") {
        failures.push(
          `--- ${name} [${setName}] ${result.kind}\n${JSON.stringify(sources[name]).slice(0, 400)}\n${"detail" in result ? result.detail : ""}${"actual" in result ? `expected:\n${result.expected}\nactual:\n${result.actual}` : ""}`,
        );
      }
    }
  }
  return { tally, failures };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const dir = resolve(PARSER_DIR, "tests/fixtures/xml");
  const sources: Record<string, string> = {};
  for (const f of readdirSync(dir).filter((f) => f.endsWith(".xml")))
    sources[f] = readFileSync(resolve(dir, f), "utf8");
  // Generated documents, where the two parsers agree on the tree (disagreements are the differential's business).
  const [count = "0", seed = "0"] = process.argv.slice(2);
  if (Number(count) > 0) {
    const r = rng(Number(seed));
    const generated = Array.from({ length: Number(count) }, () =>
      normalizeEol(generate(r)),
    );
    const sigs = sigOurs(generated);
    generated.forEach((source, i) => {
      if (compare(source, sigs[i]).length === 0 && sigs[i].ok)
        sources[`#${seed}.${i}`] = source;
    });
  }
  // Documents shaped for the printer, run as they are (the plugin accepts them; so must we).
  const [, , fmtCount = "0"] = process.argv.slice(2);
  if (Number(fmtCount) > 0) {
    const r = rng(Number(seed) + 1000);
    const docs = Array.from({ length: Number(fmtCount) }, () =>
      normalizeEol(formatDocument(r)),
    );
    const sigs = sigOurs(docs);
    let skipped = 0;
    docs.forEach((source, i) => {
      if (sigs[i].ok && compare(source, sigs[i]).length === 0)
        sources[`f${seed}.${i}`] = source;
      else skipped++;
    });
    console.log(
      `${skipped} of ${docs.length} printer-shaped documents skipped (the parsers disagree on the tree; the differential owns those)`,
    );
  }
  const { tally, failures } = await check(sources);
  const name = (failure: string) => /^--- (\S+)/.exec(failure)![1];
  const unexpected = failures.filter((f) => !(name(f) in CONSEQUENCES));
  const stale = Object.keys(CONSEQUENCES).filter(
    (n) => n in sources && !failures.some((f) => name(f) === n),
  );
  console.log(
    tally,
    `${failures.length - unexpected.length} outputs differ as recorded (${Object.keys(CONSEQUENCES).join(", ")})`,
  );
  console.log(
    (process.env.ALL === "1" ? failures : unexpected)
      .slice(0, Number(process.env.SHOW ?? 5))
      .join("\n\n"),
  );
  for (const n of stale)
    console.log(
      `stale consequence: ${n} no longer differs; delete it from CONSEQUENCES`,
    );
  process.exitCode = unexpected.length || stale.length ? 1 : 0;
}

// The differential: our signature against the oracle's, and error-or-accept agreement with the norm.
//
//   node src/run.ts [count=5000] [seed=0]     generated and mutated inputs
//   node src/run.ts --files <file>...         the same comparison on real files
//
// Env: NO_QUIRKS=1 shows the exempted mismatches too, ALL=1 every failure (default: a few per kind),
// ERRORS=1 the oracle's and our error messages by count. SIG_BIN points at a prebuilt `sig-batch`.

import { readFileSync } from "node:fs";
import { generate, rng } from "./gen.ts";
import {
  compare,
  norm,
  oracle,
  oracleDefinition,
  ours,
  show,
} from "./oracle.ts";

const args = process.argv.slice(2);
const files = args[0] === "--files";
const sources =
  files ?
    args.slice(1).map((f) => readFileSync(f, "utf8"))
  : (() => {
      const [count = "5000", seed = "0"] = args;
      const random = rng(Number(seed));
      return Array.from({ length: Number(count) }, () => generate(random));
    })();
const labels = files ? args.slice(1) : sources.map((_, i) => `#${i}`);

const results = ours(sources);
const noQuirks = process.env.NO_QUIRKS === "1";
const limit = process.env.ALL === "1" ? Infinity : 3;
const fired = new Map<string, number>(
  Object.keys(oracleDefinition.quirks).map((quirk) => [quirk, 0]),
);
const shown = new Map<string, number>();
const errors = new Map<string, number>();
let failures = 0;
let exempted = 0;

results.forEach((o, i) => {
  const source = sources[i];
  if (process.env.ERRORS === "1") {
    const message = o.ok ? "(ok)" : o.error.replace(/ at \d+\.\.\d+$/, "");
    errors.set(`ours: ${message}`, (errors.get(`ours: ${message}`) ?? 0) + 1);
    const r = oracle(source);
    const text = r.ok ? "(ok)" : r.error.replace(/ ?\(\d+:\d+\)$/, "");
    errors.set(`oracle: ${text}`, (errors.get(`oracle: ${text}`) ?? 0) + 1);
  }
  if (!o.ok && o.error.startsWith("invariant:")) {
    failures++;
    console.log(
      `INVARIANT ${labels[i]}: ${o.error}\n  ${JSON.stringify(source)}`,
    );
    return;
  }
  const kinds = compare(source, o);
  if (kinds.length === 0) return;
  // Every kind of mismatch needs an exemption that names it.
  const applicable = Object.entries(oracleDefinition.quirks).filter(
    ([, quirk]) => quirk.applies(source, o),
  );
  const covered = kinds.every((kind) =>
    applicable.some(([, quirk]) => quirk.kinds.includes(kind)),
  );
  const matching =
    covered ?
      applicable
        .filter(([, quirk]) => kinds.some((kind) => quirk.kinds.includes(kind)))
        .map(([name]) => name)
    : [];
  if (matching.length > 0 && !noQuirks) {
    exempted++;
    for (const name of matching) fired.set(name, (fired.get(name) ?? 0) + 1);
    return;
  }
  failures++;
  for (const kind of kinds) {
    const count = shown.get(kind) ?? 0;
    shown.set(kind, count + 1);
    if (count >= limit) continue;
    const reference = oracle(source);
    const [ours1] = ours([source]);
    const reference1 = oracle(source);
    console.log(
      `MISMATCH ${kind} ${labels[i]} (all: ${kinds.join(", ")})\n  source: ${show(source)}`,
    );
    console.log(`  ours:   ${ours1.ok ? show(ours1.sig) : ours1.error}`);
    console.log(
      `  oracle: ${reference1.ok ? show(reference1.sig) : reference1.error}`,
    );
    console.log(`  norm:   ${norm(source) ? "accepts" : "rejects"}`);
    void reference;
  }
});

if (process.env.ERRORS === "1") {
  for (const [message, count] of [...errors].sort((a, b) => b[1] - a[1]))
    console.log(`${String(count).padStart(6)}  ${message}`);
}
console.log(
  `\n${sources.length} inputs: ${failures} failing, ${exempted} exempted by quirks`,
);
console.log(
  `quirks fired: ${[...fired].map(([name, n]) => `${name}=${n}`).join(", ") || "(none)"}`,
);
console.log(
  `mismatches by kind: ${[...shown].map(([k, n]) => `${k}=${n}`).join(", ") || "(none)"}`,
);
process.exit(failures > 0 ? 1 : 0);

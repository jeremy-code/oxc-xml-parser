// The W3C XML Conformance Test Suite (xmlconf, 2003-12-10) against our parser, the oracle and the norm.
//
//   XMLCONF=/path/to/xmlconf node conformance.ts            summary, every case that deviates from the suite
//   XMLCONF=... node conformance.ts --check                 fail unless the deviations are exactly those in conformance.expected.json
//   XMLCONF=... node conformance.ts --update                rewrite conformance.expected.json from the current deviations
//   XMLCONF=... node conformance.ts --rows rows.json        every case and every result, for digging
//
// The suite is not vendored: its parts carry different licences (James Clark's xmltest may not be redistributed outside his
// zip; Sun's is "All Rights Reserved"). A copy is read from `XMLCONF` (the `xmlconf` directory of xmlts20031210.zip).
//
// Reading the suite for a loose parser: we parse the document, never the DTD (the internal subset is one opaque span),
// resolve no entity, and read UTF-8 only. So a case is judged only by its own document: `valid` and `invalid` (not valid but
// well-formed) must be accepted, `not-wf` rejected; the cases that need more than that are skipped, each with its reason:
//   xml-1.1       VERSION or RECOMMENDATION says 1.1 (we read XML 1.0, fifth edition)
//   encoding      not UTF-8 text (UTF-16, ISO-8859-x, Shift_JIS, EUC-JP, ...) or non-ASCII text declared as another encoding
//   error         TYPE="error": the suite leaves the outcome to the reader
//   edition       the case applies to editions before the fifth, whose name characters differ (we follow the fifth)
// A deviation (ours differs from the suite) is a decision (conformance.expected.json, `reason`), as DIVERGENCES.md's entries are.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { astOf } from "./m5.ts";
import {
  compare,
  norm,
  oracle,
  oracleDefinition,
  ours,
  type Result,
} from "./oracle.ts";
import { PACKAGE_DIR } from "./constants.ts";

type Test = Record<string, string> & { file: string; manifest: string };

function attributes(tag: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [, name, quoted] of tag.matchAll(
    /([\w:.-]+)\s*=\s*("[^"]*"|'[^']*')/g,
  ))
    out[name] = quoted.slice(1, -1);
  return out;
}

/** Every TEST of every manifest `xmlconf.xml` includes, with the path of its document. */
export function loadSuite(root: string): Test[] {
  const index = readFileSync(join(root, "xmlconf.xml"), "utf8");
  const manifests = [
    ...index.matchAll(/<!ENTITY\s+\S+\s+SYSTEM\s+"([^"]+)"/g),
  ].map((m) => m[1]);
  const tests: Test[] = [];
  for (const manifest of manifests) {
    const path = join(root, manifest);
    if (!existsSync(path)) continue;
    const text = readFileSync(path, "utf8");
    // `xml:base` is on a TESTCASES element of the manifest or of the index that includes it (so also try the index's).
    const bases = [...text.matchAll(/<TESTCASES\b[^>]*>/g)].map((m) => ({
      at: m.index!,
      base: attributes(m[0])["xml:base"] ?? "",
    }));
    for (const m of text.matchAll(/<TEST\b[^>]*>/g)) {
      const a = attributes(m[0]);
      if (!a.URI || !a.ID) continue;
      const own = [...bases].reverse().find((b) => b.at < m.index!)?.base ?? "";
      const candidates = [
        join(dirname(path), own, a.URI),
        join(dirname(path), a.URI),
        join(root, dirname(manifest).split("/")[0], own, a.URI),
        join(root, own, a.URI),
      ];
      const file = candidates.find((c) => existsSync(c));
      if (file) tests.push({ ...a, file, manifest } as Test);
    }
  }
  return tests;
}

type Row = {
  id: string;
  type: string;
  file: string;
  skip?: string;
  expected?: "accept" | "reject";
  ours?: boolean;
  oracle?: boolean;
  norm?: boolean;
  error?: string;
  /** Why we differ from the suite or from the oracle, when we do (see `REASONS`). */
  reason?: string;
  /** The differential's verdict on this document: mismatches nothing in the quirk table explains. */
  unexplained?: string[];
};

/** Why a case may deviate from the suite. Each names a decision: DIVERGENCES.md (Kept), the design's non-goals, or a skip. */
export const REASONS: Record<string, string> = {
  dtd: "Non-goal: the DTD is not parsed (the internal subset is one opaque span; an external subset is never read), so what it gets wrong, or what a document gets wrong against it, is not seen.",
  "entity-declared":
    "Non-goal: references are never validated or expanded (no DTD is read), so an undeclared entity is not an error.",
  namespaces:
    "Non-goal: namespaces are not resolved; names with colons are read as written.",
  ...Object.fromEntries(
    Object.keys(oracleDefinition.quirks).map((name) => [
      name,
      `The quirk of that name in oracle.ts and its DIVERGENCES.md entry.`,
    ]),
  ),
};

/** UTF-8 text of the document, or why it is not read here. */
function decode(path: string): { text: string } | { skip: string } {
  let bytes = readFileSync(path);
  if (bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf)
    bytes = bytes.subarray(3); // callers strip a BOM
  if (
    (bytes[0] === 0xfe && bytes[1] === 0xff) ||
    (bytes[0] === 0xff && bytes[1] === 0xfe) ||
    (bytes[0] === 0 && bytes[1] === 0x3c) ||
    (bytes[0] === 0x3c && bytes[1] === 0)
  ) {
    return { skip: "encoding" };
  }
  let text: string;
  try {
    text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return { skip: "encoding" };
  }
  const declared = /^<\?xml[^>]*encoding\s*=\s*["']([^"']+)["']/.exec(
    text,
  )?.[1];
  // eslint-disable-next-line no-control-regex
  if (declared && !/^utf-?8$/i.test(declared) && /[^\u0000-\u007f]/.test(text))
    return { skip: "encoding" };
  return { text };
}

/** The document without its DOCTYPE (by our own span), or undefined when it has none or we reject it. */
function withoutDocType(text: string): string | undefined {
  const [ast] = astOf([text]);
  if (typeof ast === "string") return undefined;
  const dt = ast.children.find((c: { k: string }) => c.k === "dt");
  if (!dt) return undefined;
  const bytes = Buffer.from(text, "utf8");
  return Buffer.concat([
    bytes.subarray(0, dt.span[0]),
    bytes.subarray(dt.span[1]),
  ]).toString("utf8");
}

/** The reason a judged case deviates from the suite, or "unexplained". */
function reasonOf(
  t: Test,
  text: string,
  o: Result,
  normAccepts: boolean,
): string {
  if (/NS1\.0/.test(t.RECOMMENDATION ?? "")) return "namespaces";
  if (/<!DOCTYPE/.test(text)) {
    // Blame the DTD only when the rest of the document is well-formed: judge it without the DOCTYPE.
    const rest = withoutDocType(text);
    if (rest !== undefined) {
      const [o2] = ours([rest]);
      if (o2.ok && !norm(rest)) return reasonOf(t, rest, o2, false);
      if (!o2.ok) return "dtd-and-more"; // not reached for a deviation (we accept the whole), kept to be loud
    }
    return "dtd";
  }
  if (!normAccepts) {
    // The norm rejects what we accept: one of the kept shapes, named by the quirk that covers it.
    const quirk = Object.entries(oracleDefinition.quirks).find(
      ([, q]) => q.kinds.includes("norm-rejects") && q.applies(text, o),
    );
    return quirk ? quirk[0] : "unexplained";
  }
  if (/&(?!(?:amp|lt|gt|quot|apos);)[A-Za-z_:][\w.:-]*;/.test(text))
    return "entity-declared";
  return "unexplained";
}

export function run(root: string): Row[] {
  const rows: Row[] = [];
  const todo: { row: Row; text: string; test: Test }[] = [];
  for (const t of loadSuite(root)) {
    const row: Row = {
      id: t.ID,
      type: t.TYPE,
      file: t.file.slice(root.length + 1),
    };
    if (t.VERSION === "1.1" || /1\.1/.test(t.RECOMMENDATION ?? ""))
      row.skip = "xml-1.1";
    else if (t.TYPE === "error") row.skip = "error";
    else {
      const d = decode(t.file);
      if ("skip" in d) row.skip = d.skip;
      else {
        row.expected = t.TYPE === "not-wf" ? "reject" : "accept";
        todo.push({ row, text: d.text, test: t });
      }
    }
    rows.push(row);
  }
  const results = ours(todo.map((t) => t.text));
  todo.forEach(({ row, text, test }, i) => {
    const o = results[i];
    row.ours = o.ok;
    if (!o.ok) row.error = o.error;
    row.oracle = oracle(text).ok;
    row.norm = norm(text);
    if ((row.expected === "accept") !== row.ours)
      row.reason = reasonOf(test, text, o, row.norm);
    // The differential on the same document: every mismatch with the oracle or the norm needs a quirk that names its kind.
    const kinds = compare(text, o);
    const applicable = Object.entries(oracleDefinition.quirks).filter(([, q]) =>
      q.applies(text, o),
    );
    const missing = kinds.filter(
      (kind) => !applicable.some(([, q]) => q.kinds.includes(kind)),
    );
    if (missing.length) row.unexplained = missing;
  });
  return rows;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const root = resolve(process.env.XMLCONF ?? "");
  if (!process.env.XMLCONF || !existsSync(join(root, "xmlconf.xml"))) {
    console.error("set XMLCONF to the xmlconf directory of xmlts20031210.zip");
    process.exit(2);
  }
  const rows = run(root);
  const argv = process.argv.slice(2);
  if (argv[0] === "--rows")
    writeFileSync(argv[1], JSON.stringify(rows, null, 1));
  const judged = rows.filter((r) => r.expected);
  const skipped: Record<string, number> = {};
  for (const r of rows)
    if (r.skip) skipped[r.skip] = (skipped[r.skip] ?? 0) + 1;
  const deviations = judged.filter((r) => r.reason);
  console.log(
    `${rows.length} cases: ${judged.length} judged (${judged.length - deviations.length} as the suite says), skipped ${JSON.stringify(skipped)}`,
  );
  const byReason: Record<string, string[]> = {};
  for (const r of deviations) (byReason[r.reason!] ??= []).push(r.id);
  console.log(
    `deviations from the suite, by reason: ${JSON.stringify(Object.fromEntries(Object.entries(byReason).map(([k, v]) => [k, v.length])))}`,
  );
  const unexplained = judged.filter((r) => r.unexplained);
  console.log(
    `differential: ${unexplained.length} documents with a mismatch no quirk explains`,
  );
  for (const r of unexplained.slice(0, 15))
    console.log(
      `  ${r.id} (${r.file}): ${r.unexplained!.join(", ")}; ours ${r.ours}, oracle ${r.oracle}, norm ${r.norm}`,
    );
  const expectedPath = join(PACKAGE_DIR, "conformance.expected.json");
  const sorted = Object.fromEntries(
    Object.keys(byReason)
      .sort()
      .map((k) => [k, byReason[k].sort()]),
  );
  if (argv[0] === "--update") {
    writeFileSync(expectedPath, JSON.stringify(sorted, null, 1) + "\n");
    console.log(`wrote ${expectedPath}`);
  } else if (argv[0] === "--check") {
    const expected = JSON.parse(readFileSync(expectedPath, "utf8")) as Record<
      string,
      string[]
    >;
    const flat = (m: Record<string, string[]>) =>
      new Set(
        Object.entries(m).flatMap(([reason, ids]) =>
          ids.map((id) => `${id} ${reason}`),
        ),
      );
    const want = flat(expected);
    const got = flat(sorted);
    const fresh = [...got].filter((x) => !want.has(x));
    const stale = [...want].filter((x) => !got.has(x));
    for (const x of fresh) console.log(`NEW deviation: ${x}`);
    for (const x of stale)
      console.log(`STALE (no longer deviates, or another reason): ${x}`);
    if (
      fresh.length ||
      stale.length ||
      (sorted.unexplained?.length ?? 0) ||
      unexplained.length
    )
      process.exitCode = 1;
  }
}

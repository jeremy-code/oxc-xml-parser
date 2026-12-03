// Open question 4: does `Whitespace::BlankLine` on the text edges equal the plugin's blank-line rule,
// `startLine - previous endLine >= 2` between sibling fragments (xmlWhitespaceSensitivity "ignore")?
//
// The rule over the AST facts alone (no source, no line numbers):
//   fragments are the children that are not whitespace-only Text;
//   between fragments A and B the blank line is `B.leading` when B is Text, else the whitespace-only Text between
//   them (its `leading`), else none; and it is never there when A is Text: the plugin's TEXT token swallows its
//   trailing whitespace, so A ends on the line B starts or one before.
// The plugin's rule is evaluated on the plugin's own tokens (a real parse), so the two sides share nothing.
//
//   node blank.ts [count] [seed]
import { readdirSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import plugin from "@prettier/plugin-xml";
import { generate, rng } from "../src/gen.ts";
import { formatDocument } from "../src/genfmt.ts";
import { astOf, normalizeEol } from "../src/m5.ts";
import { compare, ours as sigOurs } from "../src/oracle.ts";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
type Ast = Record<string, any>;

const sources: string[] = [];
const dir = resolve(root, "crates/oxc_xml_parser/tests/fixtures/xml");
for (const f of readdirSync(dir).filter((f) => f.endsWith(".xml")))
  sources.push(normalizeEol(readFileSync(resolve(dir, f), "utf8")));
const [count = "2000", seed = "0"] = process.argv.slice(2);
const r = rng(Number(seed));
for (let i = 0; i < Number(count); i++)
  sources.push(normalizeEol(i % 2 ? generate(r) : formatDocument(r)));

// Keep documents where both parsers agree on the tree.
const sigs = sigOurs(sources);
const asts = astOf(sources);
let pairs = 0;
let blank = 0;
let docs = 0;
let unpaired = 0;
const bad: string[] = [];

/** The plugin's fragments of one element content, as [startOffset, endOffset, startLine, endLine] in source order. */
function oracleFragments(
  content: Ast,
): { start: number; startLine: number; endLine: number }[] {
  const out: { start: number; startLine: number; endLine: number }[] = [];
  const add = (start: number, startLine: number, endLine: number) =>
    out.push({ start, startLine, endLine });
  for (const t of content.Comment.concat(content.PROCESSING_INSTRUCTION))
    add(t.startOffset, t.startLine, t.endLine);
  for (const c of content.chardata)
    if (c.TEXT)
      add(c.location.startOffset, c.location.startLine, c.location.endLine);
  for (const e of content.element.concat(content.reference))
    add(e.location.startOffset, e.location.startLine, e.location.endLine);
  return out.sort((a, b) => a.start - b.start);
}

function walk(source: string, ast: Ast, cst: Ast, label: string) {
  // ast.k === "el" | "doc"; cst is the oracle element
  if (ast.k !== "el" || !cst.content) return;
  const bytes = Buffer.from(source, "utf8");
  const text = (a: Ast) => bytes.toString("utf8", a.span[0], a.span[1]);
  // With CDATA the plugin never takes the ignore branch (isWhitespaceIgnorable is false), so the rule is not in play.
  const kids: Ast[] = ast.children;
  const hasCdata = kids.some((c) => c.k === "cd");
  const isWsText = (c: Ast) => c.k === "t" && c.content[0] === c.content[1];
  const frags = kids.filter((c) => !isWsText(c));
  const oracle = oracleFragments(cst.content);
  if (!hasCdata && oracle.length === frags.length) {
    for (let i = 1; i < frags.length; i++) {
      const a = frags[i - 1];
      const b = frags[i];
      let ours = false;
      if (a.k !== "t") {
        if (b.k === "t") ours = b.leading === "blank";
        else {
          const between = kids[kids.indexOf(a) + 1];
          if (between !== b && isWsText(between))
            ours = between.leading === "blank";
        }
      }
      const theirs = oracle[i].startLine - oracle[i - 1].endLine >= 2;
      pairs++;
      if (theirs) blank++;
      if (ours !== theirs)
        bad.push(
          `${label}: ${JSON.stringify(source.slice(Math.max(0, text(a) ? a.span[0] : 0), b.span[1] + 20))} ours=${ours} plugin=${theirs}`,
        );
    }
  } else if (!hasCdata) unpaired++;
  // recurse into element children, pairing by order (both sides list elements in source order)
  const elems = ast.children.filter((c: Ast) => c.k === "el");
  const cstElems = [...cst.content.element].sort(
    (x: Ast, y: Ast) => x.location.startOffset - y.location.startOffset,
  );
  elems.forEach((e: Ast, i: number) => walk(source, e, cstElems[i], label));
}

sources.forEach((source, i) => {
  const ast = asts[i];
  if (
    typeof ast === "string" ||
    !sigs[i].ok ||
    compare(source, sigs[i]).length > 0
  )
    return;
  let cst: Ast;
  try {
    cst = (plugin as any).parsers.xml.parse(source);
  } catch {
    return;
  }
  docs++;
  const el = ast.children.find((c: Ast) => c.k === "el");
  if (el && cst.element) walk(source, el, cst.element, `#${i}`);
});
console.log(
  `${docs} documents, ${pairs} sibling pairs (${blank} blank), ${bad.length} disagreements, ${unpaired} elements whose fragment lists differ in length`,
);
console.log(bad.slice(0, 8).join("\n"));
process.exitCode = bad.length ? 1 : 0;

// A generator aimed at the printer (m5.ts), not the parser: well-formed documents with the things the plugin's
// printer branches on: blank-line gaps, long fill text, attributes (many, long, quoted both ways, xml:space,
// xmlns), comments with prettier-ignore ranges, CDATA, PIs, references, xsl:text, embedded script / style.
import type { Rng } from "./gen.ts";

const pick = <T>(r: Rng, xs: T[]): T => xs[Math.floor(r() * xs.length)];
const chance = (r: Rng, p: number) => r() < p;
const ws = (r: Rng) => pick(r, ["", "", " ", "\n", "\n  ", "\n\n", "\n\n\n", "\t", " \n ", "\n\t\n"]);
const word = (r: Rng) => pick(r, ["alpha", "b", "gamma-delta", "x", "lorem", "ipsum", "a_very_long_word_for_wrapping_purposes", "é", "日本語", "1.5", "e.g."]);

function text(r: Rng): string {
  const n = 1 + Math.floor(r() * 12);
  let s = chance(r, 0.4) ? ws(r) : "";
  for (let i = 0; i < n; i++) s += word(r) + pick(r, [" ", " ", " ", "  ", "\n", "\n ", "\n\n"]);
  return chance(r, 0.5) ? s.trimEnd() : s;
}

function attrs(r: Rng): string {
  const n = Math.floor(r() * 5);
  const names = ["id", "class", "xmlns", "xmlns:x", "x:b", "x:a", "z", "a", "name", "xml:lang", "xsi:nil"];
  const used = new Set<string>();
  let s = "";
  for (let i = 0; i < n; i++) {
    const name = pick(r, names);
    if (used.has(name)) continue;
    used.add(name);
    const value = pick(r, ["1", "", "a b", 'say "hi"', "it's", "&amp;", "long value long value long value long value", "text/x", "&quot;q&quot;"]);
    const q = value.includes('"') ? "'" : value.includes("'") ? '"' : pick(r, ['"', "'"]);
    s += `${pick(r, [" ", " ", "  ", "\n  "])}${name}${pick(r, ["=", "=", " = "])}${q}${value}${q}`;
  }
  if (chance(r, 0.08)) s += ' xml:space="preserve"';
  return s;
}

function content(r: Rng, depth: number): string {
  const n = Math.floor(r() * 5);
  let s = chance(r, 0.5) ? ws(r) : "";
  for (let i = 0; i < n; i++) {
    const roll = r();
    if (roll < 0.35 && depth < 4) s += element(r, depth + 1);
    else if (roll < 0.65) s += text(r);
    else if (roll < 0.72) s += `<!--${pick(r, [" c ", "a\nb", " prettier-ignore-start ", " prettier-ignore-end ", ""]).replace(/^ (prettier-ignore-\w+) $/, " $1 ")}-->`.replace(/<!-- (prettier-ignore-(?:start|end)) -->/, "<!-- $1 -->");
    else if (roll < 0.78) s += `<![CDATA[${pick(r, ["x", " a\n b ", ""])}]]>`;
    else if (roll < 0.83) s += `<?${pick(r, ["pi", "t"])} ${pick(r, ["d", "a b"])}?>`;
    else if (roll < 0.9) s += pick(r, ["&amp;", "&lt;", "&#65;", "&foo;", "&#10;"]);
    else s += element(r, depth + 1);
    s += chance(r, 0.6) ? ws(r) : "";
  }
  return s;
}

function element(r: Rng, depth: number): string {
  const roll = r();
  if (roll < 0.1) return `<xsl:text${attrs(r)}>${pick(r, [" ", " x ", "\n", "a  b"])}</xsl:text>`;
  if (roll < 0.17) {
    const tag = pick(r, ["script", "style"]);
    const type = pick(r, ["text/javascript", "text/css", "text/plain", "application/x"]);
    const body = pick(r, ["let  a=1;", "a{color:red}", "\n  var x  =  1 ;\n", "x"]);
    return `<${tag} type="${type}">${body}</${tag}>`;
  }
  const name = pick(r, ["a", "b", "item", "ns:el", "xsl:value-of", "p", "Script", "STYLE"]);
  const a = attrs(r);
  if (chance(r, 0.2)) return `<${name}${a}${pick(r, ["", " ", "\n"])}/>`;
  const close = pick(r, ["", "", " ", "\n"]);
  return `<${name}${a}${pick(r, ["", " ", "\n"])}>${content(r, depth)}</${name}${close}>`;
}

export function formatDocument(r: Rng): string {
  let s = "";
  if (chance(r, 0.4)) s += `<?xml version="1.0"${chance(r, 0.5) ? ' encoding="UTF-8"' : ""}?>${ws(r)}`;
  if (chance(r, 0.2)) s += `<!DOCTYPE ${pick(r, ["a", "html"])}${pick(r, ["", ' SYSTEM "a.dtd"', ' PUBLIC "-//X//Y" "y.dtd"'])}>${ws(r)}`;
  if (chance(r, 0.2)) s += `<!-- ${pick(r, ["top", "prettier-ignore-start"])} -->${ws(r)}`;
  s += element(r, 0);
  if (chance(r, 0.2)) s += `${ws(r)}<!-- end -->`;
  return s + pick(r, ["", "\n", "\n\n"]);
}

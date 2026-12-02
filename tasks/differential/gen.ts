// Structural generator and mutator for the differential fuzz. Seeded, so every failure reproduces.

export type Rng = () => number;

/** mulberry32 */
export function rng(seed: number): Rng {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const pick = <T>(r: Rng, items: readonly T[]): T => items[Math.floor(r() * items.length)];
const chance = (r: Rng, p: number) => r() < p;
const int = (r: Rng, n: number) => Math.floor(r() * n);

const NAMES = ["a", "b", "item", "x-y", "p.q", "_u", "ns:el", "xsl:text", "A1", "a:b:c", "é", "日本", "a·b", ":c", "ñ:ü"];
const ASCII_NAMES = NAMES.slice(0, 10);
const WS = [" ", "  ", "\t", "\n", "\r\n", "\n\n", " \n ", "\r", "\n\r\n\n", "\u2028", " "];
const TEXTS = ["x", "hello world", "a > b", "]]>", "a ]] b", "  padded  ", "é ü", "日本", "a\nb", "1 < 2".replace("<", "&lt;"), "tab\there", "\u{1F600}", "a\rb", "--", "\u0001"];
const REFS = ["&amp;", "&lt;", "&unknown;", "&#10;", "&#x1F;", "&#x41;", "&#xaB;", "&ns:e;", "&#0;", "&é;", "&#x1;"];
const VALUES = ["", "1", "a b", "x>y", "a&amp;b", "a\nb", "'", '"', "&", "é", "a\tb", "]]>"];

function ws(r: Rng, p = 0.5): string {
  return chance(r, p) ? pick(r, WS) : "";
}

function name(r: Rng): string {
  return chance(r, 0.85) ? pick(r, ASCII_NAMES) : pick(r, NAMES);
}

function attribute(r: Rng): string {
  const value = pick(r, VALUES);
  const q = value.includes('"') ? "'" : chance(r, 0.7) ? '"' : "'";
  const literal = value.includes(q) ? `${q}${value.replaceAll(q, "")}${q}` : `${q}${value}${q}`;
  return `${name(r)}${chance(r, 0.15) ? pick(r, [" ", "\n"]) : ""}=${chance(r, 0.15) ? " " : ""}${literal}`;
}

function startTag(r: Rng, tag: string): string {
  let out = `<${tag}`;
  for (let i = int(r, 4); i > 0; i--) out += (chance(r, 0.9) ? " " : chance(r, 0.7) ? pick(r, WS) : "") + attribute(r);
  return out + ws(r, 0.15);
}

function pi(r: Rng): string {
  const target = chance(r, 0.9) ? pick(r, ["pi", "target", "xml-stylesheet", "XML", "a.b", "xml-model"]) : pick(r, ["é", "日"]);
  const data = pick(r, ["", "data", "a b c", "href=\"x\"", "multi\nline", "a?b", "a>b", "x ?", "a\rb", "<a>", "x?>y"]);
  return data === "" ? `<?${target}${ws(r, 0.2)}?>` : `<?${target} ${data.replaceAll("?>", "?")}?>`;
}

function comment(r: Rng): string {
  const text = pick(r, ["", " c ", " prettier-ignore-start ", " prettier-ignore-end ", "a\nb", " -- ", " ]]> ", " a\rb ", "<a/>", "é", "\u2028"]);
  return `<!--${text}-->`;
}

function cdata(r: Rng): string {
  const text = pick(r, ["", "x", "<a>&amp;</a>", "a\nb", "]]", "a]b", "\r", "é"]);
  return `<![CDATA[${text}]]>`;
}

function content(r: Rng, depth: number): string {
  let out = "";
  for (let i = int(r, 5); i > 0; i--) {
    const kind = int(r, 10);
    if (kind < 3) out += ws(r, 0.5) + pick(r, TEXTS) + ws(r, 0.5);
    else if (kind < 4) out += pick(r, REFS);
    else if (kind < 5) out += comment(r);
    else if (kind < 6) out += cdata(r);
    else if (kind < 7) out += pi(r);
    else if (kind < 8) out += ws(r, 1);
    else if (depth > 0) out += element(r, depth - 1);
  }
  return out;
}

function element(r: Rng, depth: number): string {
  const tag = name(r);
  const open = startTag(r, tag);
  const k = int(r, 10);
  if (k < 2) return open + "/>";
  const inner = k < 3 ? "" : content(r, depth);
  return `${open}>${inner}</${chance(r, 0.03) ? name(r) : tag}${ws(r, 0.1)}>`;
}

function doctype(r: Rng): string {
  const lit = () => pick(r, ['"a.dtd"', "'a.dtd'", '"-//A//B//EN"', '""', '"a b"', '"a<b"', "'a\"b'", '"é"']);
  const sp = () => (chance(r, 0.8) ? " " : pick(r, WS.slice(0, 5)));
  const body = pick(r, [
    "",
    `${sp()}SYSTEM${sp()}${lit()}`,
    `${sp()}PUBLIC${sp()}${lit()}${sp()}${lit()}`,
    `${sp()}PUBLIC${sp()}${lit()}`,
    `${sp()}SYSTEM`,
    ` [ <!ELEMENT a (#PCDATA)> ]`,
    ` SYSTEM "a.dtd" [ <!ENTITY e "]"> <!-- ] --> ]`,
    ` []`,
  ]);
  return `<!DOCTYPE${sp()}${pick(r, ASCII_NAMES)}${body}${ws(r, 0.3)}>`;
}

function xmlDecl(r: Rng): string {
  const parts = pick(r, [['version="1.0"'], ['version="1.0"', 'encoding="UTF-8"'], ["version='1.0'", "standalone='yes'"], [], ['version = "1.1"']]);
  return `<?xml${pick(r, [" ", "\t", "\n", "  "])}${parts.join(pick(r, [" ", "  ", "\n"]))}${ws(r, 0.3)}?>`;
}

function misc(r: Rng): string {
  let out = "";
  for (let i = int(r, 3); i > 0; i--) out += ws(r, 0.7) + (chance(r, 0.5) ? comment(r) : pi(r));
  return out + ws(r, 0.5);
}

export function document(r: Rng): string {
  let out = "";
  if (chance(r, 0.3)) out += xmlDecl(r);
  out += misc(r);
  if (chance(r, 0.25)) out += doctype(r) + misc(r);
  out += element(r, 3);
  return out + misc(r);
}

// Shapes the generator rarely reaches by itself: token soup, and cuts at tag boundaries.
const TOKENS = ["<", ">", "/", "</", "/>", "<a", "<b:c", " ", "\n", "\r", "=", '"', "'", "&", ";", "&amp;", "&#x1F;", "<!--", "-->", "<![CDATA[", "]]>", "<?", "?>", "<?xml ", "<!DOCTYPE", "<!", "é", "日", "x", ":", "-", "<!ELEMENT a>", "<!DOCTYPE a>", "[", "]", "﻿", "\u2028", "\0"];

export function mutate(r: Rng, source: string): string {
  let s = source;
  for (let n = 1 + int(r, 3); n > 0; n--) {
    const at = int(r, s.length + 1);
    switch (int(r, 4)) {
      case 0:
        s = s.slice(0, at) + pick(r, TOKENS) + s.slice(at);
        break;
      case 1:
        s = s.slice(0, at) + s.slice(at + 1 + int(r, 6));
        break;
      case 2: {
        // duplicate a stretch
        const len = 1 + int(r, 12);
        s = s.slice(0, at) + s.slice(at, at + len) + s.slice(at);
        break;
      }
      default:
        s = s.slice(0, at) + pick(r, WS) + s.slice(at);
    }
  }
  return s;
}

/** Valid UTF-8 only: a cut through a surrogate pair is repaired (`&str` cannot hold a lone surrogate). */
export function generate(r: Rng): string {
  return generateRaw(r).toWellFormed();
}

function generateRaw(r: Rng): string {
  const base = (chance(r, 0.01) ? "\uFEFF" : "") + document(r);
  if (chance(r, 0.35)) return mutate(r, base);
  if (chance(r, 0.03)) {
    let soup = "";
    for (let i = int(r, 20); i > 0; i--) soup += pick(r, TOKENS);
    return soup;
  }
  return base;
}

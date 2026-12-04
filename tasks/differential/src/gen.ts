// Structural generator and mutator for the differential fuzz. Seeded, so every failure reproduces.

/** mulberry32 */
export const rng = (seed: number): (() => number) => {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
};

const pick = <T>(r: () => number, items: readonly T[]): T =>
  items[Math.floor(r() * items.length)];
const chance = (r: () => number, p: number) => r() < p;
const int = (r: () => number, n: number) => Math.floor(r() * n);

const ASCII_NAMES = [
  "a",
  "b",
  "item",
  "x-y",
  "p.q",
  "_u",
  "ns:el",
  "xsl:text",
  "A1",
  "a:b:c",
];

const NAMES = [...ASCII_NAMES, "é", "日本", "a·b", ":c", "ñ:ü"];
const WS = [
  " ",
  "  ",
  "\t",
  "\n",
  "\r\n",
  "\n\n",
  " \n ",
  "\r",
  "\n\r\n\n",
  "\u2028",
  " ",
];
const TEXTS = [
  "x",
  "hello world",
  "a > b",
  "]]>",
  "a ]] b",
  "  padded  ",
  "é ü",
  "日本",
  "a\nb",
  "1 &lt; 2",
  "tab\there",
  "\u{1F600}",
  "a\rb",
  "--",
  "\u0001",
];
const REFERENCES = [
  "&amp;",
  "&lt;",
  "&unknown;",
  "&#10;",
  "&#x1F;",
  "&#x41;",
  "&#xaB;",
  "&ns:e;",
  "&#0;",
  "&é;",
  "&#x1;",
];
const VALUES = [
  "",
  "1",
  "a b",
  "x>y",
  "a&amp;b",
  "a\nb",
  "'",
  '"',
  "&",
  "é",
  "a\tb",
  "]]>",
];

const whitespace = (r: () => number, p = 0.5): string =>
  chance(r, p) ? pick(r, WS) : "";

const name = (r: () => number): string =>
  chance(r, 0.85) ? pick(r, ASCII_NAMES) : pick(r, NAMES);

const attribute = (r: () => number): string => {
  const value = pick(r, VALUES);
  const q =
    value.includes('"') ? "'"
    : chance(r, 0.7) ? '"'
    : "'";
  const literal =
    value.includes(q) ?
      `${q}${value.replaceAll(q, "")}${q}`
    : `${q}${value}${q}`;
  return `${name(r)}${chance(r, 0.15) ? pick(r, [" ", "\n"]) : ""}=${chance(r, 0.15) ? " " : ""}${literal}`;
};

const startTag = (r: () => number, tag: string): string => {
  let output = `<${tag}`;
  for (let i = int(r, 4); i > 0; i--) {
    output +=
      (chance(r, 0.9) ? " "
      : chance(r, 0.7) ? pick(r, WS)
      : "") + attribute(r);
  }
  return output + whitespace(r, 0.15);
};

const processingInstruction = (r: () => number): string => {
  const target =
    chance(r, 0.9) ?
      pick(r, ["pi", "target", "xml-stylesheet", "XML", "a.b", "xml-model"])
    : pick(r, ["é", "日"]);
  const data = pick(r, [
    "",
    "data",
    "a b c",
    'href="x"',
    "multi\nline",
    "a?b",
    "a>b",
    "x ?",
    "a\rb",
    "<a>",
    "x?>y",
  ]);
  return data === "" ?
      `<?${target}${whitespace(r, 0.2)}?>`
    : `<?${target} ${data.replaceAll("?>", "?")}?>`;
};

const comment = (r: () => number): string => {
  const text = pick(r, [
    "",
    " c ",
    " prettier-ignore-start ",
    " prettier-ignore-end ",
    "a\nb",
    " -- ",
    " ]]> ",
    " a\rb ",
    "<a/>",
    "é",
    "\u2028",
  ]);
  return `<!--${text}-->`;
};

const cdata = (r: () => number): string => {
  const text = pick(r, [
    "",
    "x",
    "<a>&amp;</a>",
    "a\nb",
    "]]",
    "a]b",
    "\r",
    "é",
  ]);
  return `<![CDATA[${text}]]>`;
};

const content = (r: () => number, depth: number): string => {
  let output = "";
  for (let i = int(r, 5); i > 0; i--) {
    const kind = int(r, 10);
    if (kind < 3) {
      output += whitespace(r, 0.5) + pick(r, TEXTS) + whitespace(r, 0.5);
    } else if (kind < 4) {
      output += pick(r, REFERENCES);
    } else if (kind < 5) {
      output += comment(r);
    } else if (kind < 6) {
      output += cdata(r);
    } else if (kind < 7) {
      output += processingInstruction(r);
    } else if (kind < 8) {
      output += whitespace(r, 1);
    } else if (depth > 0) {
      output += element(r, depth - 1);
    }
  }
  return output;
};

const element = (r: () => number, depth: number): string => {
  const tag = name(r);
  const open = startTag(r, tag);
  const k = int(r, 10);
  if (k < 2) {
    return open + "/>";
  }
  const inner = k < 3 ? "" : content(r, depth);
  return `${open}>${inner}</${chance(r, 0.03) ? name(r) : tag}${whitespace(r, 0.1)}>`;
};

const doctype = (r: () => number): string => {
  const lit = () =>
    pick(r, [
      '"a.dtd"',
      "'a.dtd'",
      '"-//A//B//EN"',
      '""',
      '"a b"',
      '"a<b"',
      "'a\"b'",
      '"é"',
    ]);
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
  return `<!DOCTYPE${sp()}${pick(r, ASCII_NAMES)}${body}${whitespace(r, 0.3)}>`;
};

const xmlDeclaration = (r: () => number): string => {
  const parts = pick(r, [
    ['version="1.0"'],
    ['version="1.0"', 'encoding="UTF-8"'],
    ["version='1.0'", "standalone='yes'"],
    [],
    ['version = "1.1"'],
  ]);
  return `<?xml${pick(r, [" ", "\t", "\n", "  "])}${parts.join(pick(r, [" ", "  ", "\n"]))}${whitespace(r, 0.3)}?>`;
};

const misc = (r: () => number): string => {
  let output = "";
  for (let i = int(r, 3); i > 0; i--) {
    output +=
      whitespace(r, 0.7) +
      (chance(r, 0.5) ? comment(r) : processingInstruction(r));
  }
  return output + whitespace(r, 0.5);
};

export const document = (r: () => number): string => {
  let output = "";
  if (chance(r, 0.3)) {
    output += xmlDeclaration(r);
  }
  output += misc(r);
  if (chance(r, 0.25)) {
    output += doctype(r) + misc(r);
  }
  output += element(r, 3);
  return output + misc(r);
};

// Shapes the generator rarely reaches by itself: token soup, and cuts at tag boundaries.
const TOKENS = [
  "<",
  ">",
  "/",
  "</",
  "/>",
  "<a",
  "<b:c",
  " ",
  "\n",
  "\r",
  "=",
  '"',
  "'",
  "&",
  ";",
  "&amp;",
  "&#x1F;",
  "<!--",
  "-->",
  "<![CDATA[",
  "]]>",
  "<?",
  "?>",
  "<?xml ",
  "<!DOCTYPE",
  "<!",
  "é",
  "日",
  "x",
  ":",
  "-",
  "<!ELEMENT a>",
  "<!DOCTYPE a>",
  "[",
  "]",
  "﻿",
  "\u2028",
  "\0",
];

export const mutate = (r: () => number, source: string): string => {
  let currSource = source;
  for (let n = 1 + int(r, 3); n > 0; n--) {
    const at = int(r, currSource.length + 1);
    switch (int(r, 4)) {
      case 0:
        currSource =
          currSource.slice(0, at) + pick(r, TOKENS) + currSource.slice(at);
        break;
      case 1:
        currSource =
          currSource.slice(0, at) + currSource.slice(at + 1 + int(r, 6));
        break;
      case 2: {
        // duplicate a stretch
        const len = 1 + int(r, 12);
        currSource =
          currSource.slice(0, at) +
          currSource.slice(at, at + len) +
          currSource.slice(at);
        break;
      }
      default:
        currSource =
          currSource.slice(0, at) + pick(r, WS) + currSource.slice(at);
    }
  }
  return currSource;
};

/** Valid UTF-8 only: a cut through a surrogate pair is repaired (`&str` cannot hold a lone surrogate). */
export const generate = (r: () => number): string =>
  generateRaw(r).toWellFormed();

const generateRaw = (r: () => number): string => {
  const base = (chance(r, 0.01) ? "\uFEFF" : "") + document(r);
  if (chance(r, 0.35)) {
    return mutate(r, base);
  }
  if (chance(r, 0.03)) {
    let soup = "";
    for (let i = int(r, 20); i > 0; i--) {
      soup += pick(r, TOKENS);
    }
    return soup;
  }
  return base;
};

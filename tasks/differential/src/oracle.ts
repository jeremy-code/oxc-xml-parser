// The readers the differential compares, and the exemptions for each deliberate divergence.
//
// - ours: `tasks/sig` (`sig-batch`), our AST's signature (shapes in its doc comment).
// - oracle: `@xml-tools/parser` 1.0.11 through `@prettier/plugin-xml`'s `simplifyCST`, reduced to the same shapes.
// - norm: XML 1.0 (Fifth Edition) well-formedness, read by `xmllint`, ignoring unresolvable entities
//   (the parser never validates or expands references).
//
// Every quirk is a named exemption matched to a `runner:` line in DIVERGENCES.md
// (`crates/oxc_xml_parser/tests/divergences.rs` holds them to each other).

import { spawnSync } from "node:child_process";
import plugin from "@prettier/plugin-xml";
import { BIN_DIR, ROOT_DIR } from "./constants.ts";

export type Sig = unknown;
export type Result = { ok: true; sig: Sig } | { ok: false; error: string };

// ---- ours -------------------------------------------------------------------------------------

let built = false;
const sigBinary = (): string => {
  if ("SIG_BIN" in process.env && process.env["SIG_BIN"] !== undefined) {
    return process.env["SIG_BIN"];
  }
  if (!built) {
    const build = spawnSync(
      "cargo",
      [
        "build",
        "-q",
        "-p",
        "sig",
        ...(process.env.CARGO_ARGS?.split(" ").filter(Boolean) ?? []),
      ],
      { cwd: ROOT_DIR, stdio: "inherit" },
    );
    if (build.status !== 0)
      throw new Error(
        "cargo build -p sig failed (set SIG_BIN to a prebuilt sig-batch)",
      );
    built = true;
  }
  return BIN_DIR;
};

export const ours = (
  sources: string[],
  binary: string = sigBinary(),
): Result[] => {
  const output: Result[] = [];
  // Batches keep one process per few thousand inputs and the JSON small.
  for (let i = 0; i < sources.length; i += 2000) {
    const batch = sources.slice(i, i + 2000);
    const run = spawnSync(binary, [], {
      input: JSON.stringify(batch),
      encoding: "utf8",
      maxBuffer: 1 << 30,
    });
    if (run.status !== 0) {
      throw new Error(
        `sig-batch failed (a panic is a bug): ${run.stderr}\nin one of ${JSON.stringify(batch).slice(0, 2000)}`,
      );
    }
    for (const value of JSON.parse(run.stdout) as unknown[]) {
      output.push(
        typeof value === "string" ?
          { ok: false, error: value }
        : { ok: true, sig: value },
      );
    }
  }
  return output;
};

// ---- the oracle -------------------------------------------------------------------------------

type Cst = Record<string, any>;

/** The plugin's `parser.parse` (lexer and parser errors throw), reduced to our signature shapes. */
export const oracle = (source: string): Result => {
  let cst: Cst;
  try {
    cst = (plugin as any).parsers.xml.parse(source);
  } catch (error) {
    return {
      ok: false,
      error: error instanceof Error ? error.message : String(error),
    };
  }
  return {
    ok: true,
    sig: sortedChildren(cst, ["prolog", "docTypeDecl", "element", "misc"]),
  };
};

/** The children of a `document` or `content`, back in source order (the plugin sorts them by offset too). */
const sortedChildren = (node: Cst, keys: string[]): unknown[] => {
  const items: { at: number; node: any; token: boolean }[] = [];
  for (const key of [
    ...keys,
    "CData",
    "Comment",
    "chardata",
    "PROCESSING_INSTRUCTION",
    "reference",
  ]) {
    const value = node[key];
    if (!value) {
      continue;
    }
    for (const item of Array.isArray(value) ? value : [value]) {
      const token = "image" in item;
      items.push({
        at: token ? item.startOffset : item.location.startOffset,
        node: item,
        token,
      });
    }
  }
  items.sort((a, b) => a.at - b.at);
  const output: unknown[] = [];
  for (const { node: item, token } of items) {
    if (token) {
      output.push(rawToken(item.tokenType.name, item.image));
      continue;
    }
    switch (item.name) {
      case "chardata": {
        // SEA_WS and TEXT fragments of one run merge
        const raw = (item.SEA_WS ?? "") + (item.TEXT ?? "");
        const last = output.at(-1);
        if (Array.isArray(last) && last[0] === "t") {
          last[1] += raw;
        } else {
          output.push(["t", raw]);
        }
        break;
      }
      case "reference":
        output.push(["r", item.CharRef ?? item.EntityRef]);
        break;
      case "element":
        output.push(element(item));
        break;
      case "prolog":
        output.push(["xd", item.attribute.map(attribute)]);
        break;
      case "docTypeDecl":
        output.push(["dt", item.Name, externalId(item.externalID)]);
        break;
      case "misc": {
        if (item.SEA_WS) {
          break;
        }
        output.push(
          rawToken(
            item.Comment ? "Comment" : "PROCESSING_INSTRUCTION",
            item.Comment ?? item.PROCESSING_INSTRUCTION,
          ),
        );
        break;
      }
      default:
        throw new Error(`unknown node ${item.name}`);
    }
  }
  return output;
};

const rawToken = (type: string, image: string): unknown => {
  switch (type) {
    case "Comment":
      return ["c", image.slice(4, -3)];
    case "CData":
      return ["x", image];
    case "PROCESSING_INSTRUCTION": {
      const m = /^([:A-Za-z_][-.:\w·̀-ͯ‿-⁀]*)[ \t\r\n]*([\s\S]*)$/.exec(
        image.slice(2, -2),
      );
      return ["pi", m![1], m![2]];
    }
    default:
      throw new Error(`unknown token ${type}`);
  }
};

const attribute = (a: Cst): unknown => [a.Name, a.STRING];

const externalId = (e: Cst | null): unknown =>
  e === null ? null
  : e.System ? ["SYSTEM", e.SystemLiteral]
  : ["PUBLIC", e.PubIDLiteral, e.SystemLiteral];

const element = (e: Cst): unknown => {
  let flags = "";
  if (e.SLASH_CLOSE) {
    flags += "/";
  }
  if (e.END) {
    flags += "e";
  }
  const children = e.content ? sortedChildren(e.content, ["element"]) : [];
  return ["el", e.Name, flags, e.attribute.map(attribute), children];
};

// ---- the norm ---------------------------------------------------------------------------------

// The quirks are based on libxml2 2.14+ (see DIVERGENCES.md).
//
// 2.14 and later:
// - skips checking for leading content once an error was found, such as
//   namespace errors (an undeclared prefix, a malformed QName) and undeclared
//   entities (which the norm does not count). Content after the root is then
//   ignored
// - report `<a:b:c\r\n>` (a carriage return in the start tag) as a tag
//   mismatch.
let libxmlVersion: number | undefined;

/** `xmllint`'s version as libxml2 numbers it (21501 is 2.15.1); 0 if unknown. */
export const getLibxmlVersion = (): number => {
  const version = /libxml version (\d+)/.exec(
    spawnSync("xmllint", ["--version"], { encoding: "utf8" }).stderr,
  )?.[1];
  return version === undefined ? 0 : Number(version);
};

/**
 * Whether a conforming reader reads the document as well-formed. Unresolvable entities do not count:
 * references are never validated or expanded.
 */
export const norm = (source: string): boolean => {
  if (libxmlVersion === undefined) {
    libxmlVersion = getLibxmlVersion();
    if (libxmlVersion === 0) {
      console.error("warning: xmllint is not installed");
    } else if (Math.floor(libxmlVersion / 100) < 214) {
      console.error(
        `warning: xmllint is libxml2 ${libxmlVersion}, the quirks are based on 2.14+: mismatches with the norm may be the norm's`,
      );
    }
  }
  const { error, status, stderr } = spawnSync("xmllint", ["--noout", "-"], {
    input: source,
    encoding: "utf8",
  });
  if (error !== undefined) {
    throw new Error(`xmllint is needed for the norm: ${error.message}`, {
      cause: error,
    });
  }
  if (status === 0) {
    return true;
  }
  // Error lines look like `-:1: parser error : message`; ignore errors about undeclared entities.
  const errors = stderr
    .split("\n")
    .filter(
      (line) =>
        /^-:\d+: parser error/.test(line) &&
        !/Entity '.*' not defined/.test(line),
    );
  return errors.length === 0;
};

/** JSON for a console: invisible and line-terminating characters are escaped, so what is printed is what was run. */
export const show = (value: unknown): string =>
  JSON.stringify(value).replace(
    /[\u007F-\u00A0\u2000-\u200F\u2028-\u202F\uFEFF\uFFF0-\uFFFF]/g,
    (c) => `\\u${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}`,
  );

export type Kind =
  "tree" | "ours-rejects" | "ours-accepts" | "norm-rejects" | "norm-accepts";

/** The mismatches of one input, given our result. */
export const compare = (source: string, o: Result, only?: Kind): Kind[] => {
  const reference = oracle(source);
  const kinds: Kind[] = [];
  if (o.ok && reference.ok) {
    if (JSON.stringify(o.sig) !== JSON.stringify(reference.sig)) {
      kinds.push("tree");
    }
  } else if (!o.ok && reference.ok) {
    kinds.push("ours-rejects");
  } else if (o.ok && !reference.ok) {
    kinds.push("ours-accepts");
  }
  if (only && !only.startsWith("norm")) {
    return kinds;
  }
  const n = norm(source);
  if (o.ok && !n) {
    kinds.push("norm-rejects");
  }
  if (!o.ok && n) {
    kinds.push("norm-accepts");
  }
  return kinds;
};

// ---- quirks -----------------------------------------------------------------------------------

export type Quirk = {
  /** The mismatch kinds the exemption covers: it never hides a kind it does not name. */
  kinds: Kind[];
  /** Whether the input has the shape: the source, and our result for it. */
  applies: (source: string, ours: Result) => boolean;
};

/** Every node of a signature, in document order, without recursion. */
function* nodes(result: Result): Generator<any[]> {
  if (!result.ok) return;
  const stack: any[] = [...(result.sig as any[])].reverse();
  while (stack.length) {
    const node = stack.pop();
    if (!Array.isArray(node)) {
      continue;
    }
    yield node;
    if (node[0] === "el") {
      stack.push(...[...node[4]].reverse());
    }
  }
}

/** The names in our tree: elements, attributes, processing instruction targets, doctype names, entity references. */
function* names(result: Result): Generator<string> {
  for (const node of nodes(result)) {
    switch (node[0]) {
      case "el":
        yield node[1];
        for (const attribute of node[3]) {
          yield attribute[0];
        }
        break;
      case "xd":
        for (const attribute of node[1]) {
          yield attribute[0];
        }
        break;
      case "pi":
      case "dt":
        yield node[1];
        break;
      case "r":
        if (!node[1].startsWith("&#")) {
          yield node[1].slice(1, -1);
        }
        break;
    }
  }
}

/** XML 1.0 (Fifth Edition) name characters. */
const NAME_START =
  ":A-Z_a-z\\u00C0-\\u00D6\\u00D8-\\u00F6\\u00F8-\\u02FF\\u0370-\\u037D\\u037F-\\u1FFF\\u200C-\\u200D\\u2070-\\u218F\\u2C00-\\u2FEF\\u3001-\\uD7FF\\uF900-\\uFDCF\\uFDF0-\\uFFFD\\u{10000}-\\u{EFFFF}";
const NAME_CHAR = `${NAME_START}\\-.0-9\\u00B7\\u0300-\\u036F\\u203F-\\u2040`;
const PI_TARGET_THEN_DELIMITER = new RegExp(
  `<\\?[${NAME_START}][${NAME_CHAR}]*(?![${NAME_CHAR}]|[ \\t\\r\\n]|\\?>)`,
  "u",
);
/** A character or entity reference as XML 1.0 writes it (the entity name is a `Name`, so U+2028 and the like end it). */
const WELL_FORMED_REFERENCE = new RegExp(
  `&(?:#[0-9]+|#x[0-9a-fA-F]+|[${NAME_START}][${NAME_CHAR}]*);`,
  "gu",
);
const PUBID_CHAR = /^[ \r\na-zA-Z0-9\-'()+,./:=?;!*#@$_%]*$/;

const XML_DECLARATION_VALUE: Record<string, RegExp> = {
  version: /^(["'])1\.[0-9]+\1$/,
  // Any other name is an encoding the reader may not support: the input is UTF-8 text and the name is not checked.
  encoding: /^(["'])(?:UTF-8|utf-8)\1$/,
  standalone: /^(["'])(yes|no)\1$/,
};

const ORACLE_NAME = /^[:A-Za-z_][-.:\w·̀-ͯ‿-⁀]*$/;
/** The oracle's `.` and its `\r?\n` alternatives: no line break but LF, in the middle of a comment or CDATA section. */
const NOT_DOT = /[\r\u2028\u2029]/;
const CHAR_OUTSIDE =
  /[\u0000-\u0008\u000B\u000C\u000E-\u001F\uFFFE\uFFFF]|[\uD800-\uDFFF]/;

const charReferenceOutsideChar = (source: string): boolean => {
  for (const [, hex, digits] of source.matchAll(/&#(x?)([0-9a-fA-F]+);/g)) {
    const value = Number.parseInt(digits, hex ? 16 : 10);
    if (hex === "" && /[a-fA-F]/.test(digits)) {
      continue;
    }
    const ok =
      value === 9 ||
      value === 10 ||
      value === 13 ||
      (value >= 0x20 && value <= 0xd7ff) ||
      (value >= 0xe000 && value <= 0xfffd) ||
      (value >= 0x10000 && value <= 0x10ffff);
    if (!ok) {
      return true;
    }
  }
  return false;
};

/** Shapes in the input that we deliberately read differently from the oracle (or the norm, for the kept ones). */
export const oracleDefinition = {
  quirks: {
    // We read what the oracle rejects, drops or misreads
    "non-ascii-names": {
      kinds: ["ours-accepts", "tree"],
      applies: (_, o) => [...names(o)].some((name) => !ORACLE_NAME.test(name)),
    },
    "hex-character-reference": {
      kinds: ["tree", "ours-rejects"],
      applies: (source) => /&#x[0-9a-fA-F]/.test(source),
    },
    "lone-cr": {
      kinds: ["ours-accepts"],
      applies: (source) => /\r(?!\n)/.test(source),
    },
    "line-breaks-in-markup": {
      // `ours-rejects`: the oracle's lexer drops the comment it cannot lex and reads what follows, which our comment swallowed
      kinds: ["ours-accepts", "tree", "ours-rejects"],
      applies: (source) =>
        [...source.matchAll(/<\?(?:[^?]|\?(?!>))*\?>/g)].some(([pi]) =>
          /[\n\r\u2028\u2029]/.test(pi),
        ) ||
        [...source.matchAll(/<!--[^]*?-->|<!\[CDATA\[[^]*?\]\]>/g)].some(
          ([markup]) => NOT_DOT.test(markup),
        ),
    },
    "greedy-processing-instruction": {
      kinds: ["tree", "ours-accepts", "ours-rejects"],
      applies: (source) =>
        /<\?[^\n\r\u2028\u2029]*\?>[^\n\r\u2028\u2029]*\?>/.test(source),
    },
    "less-than-in-doctype-literal": {
      kinds: ["ours-accepts"],
      applies: (_, o) =>
        [...nodes(o)].some(
          (n) =>
            n[0] === "dt" &&
            n[2]?.slice(1).some((literal: string) => literal.includes("<")),
        ),
    },
    "internal-dtd-subset": {
      kinds: ["ours-accepts", "norm-rejects"],
      // quoted literals are skipped: a `>` or `[` in one does not end the declaration or open the subset
      applies: (source) =>
        /<!DOCTYPE(?:[^>["']|"[^"]*"|'[^']*')*\[/.test(source),
    },
    // we reject what the oracle accepts or drops
    "other-declarations": {
      kinds: ["ours-rejects", "tree"],
      applies: (source) =>
        /<!(?!DOCTYPE)/.test(
          source.replace(/<!--[^]*?-->|<!\[CDATA\[[^]*?\]\]>/g, ""),
        ),
    },
    "mismatched-end-tag": {
      kinds: ["ours-rejects"],
      applies: (_, o) => !o.ok && o.error.startsWith("mismatched end tag"),
    },
    // Theoretically possible to be generated, but I haven't found a seed that
    // does. Equivalent to
    // https://gitlab.gnome.org/GNOME/libxml2/-/blob/master/test/errors/doctype2.xml?ref_type=heads
    "doctype-keyword-without-space": {
      kinds: ["ours-rejects"],
      applies: (source, o) =>
        !o.ok &&
        o.error.startsWith("unexpected declaration") &&
        /<!DOCTYPE(?![ \t\r\n])/.test(source),
    },
    "doctype-external-id-without-whitespace": {
      kinds: ["ours-rejects"],
      applies: (source, o) =>
        !o.ok &&
        o.error.startsWith("invalid doctype") &&
        (source.match(/<!DOCTYPE(?:[^>["']|"[^"]*"|'[^']*')*/g) ?? []).some(
          (declaration) =>
            /(?:SYSTEM|PUBLIC)["']|"[^"]*"["']|'[^']*'["']/.test(declaration),
        ),
    },
    "attributes-without-whitespace": {
      kinds: ["ours-rejects"],
      applies: (source, o) =>
        !o.ok &&
        o.error.startsWith("invalid attribute") &&
        /["'][A-Za-z_:]/.test(source),
    },
    // kept: we accept what the norm rejects, because a printer can print it as written
    "whitespace-in-tags": {
      kinds: ["norm-rejects"],
      applies: (source) => /<\/?[ \t\r\n]/.test(source),
    },
    "duplicate-attributes": {
      kinds: ["norm-rejects"],
      applies: (_, o) =>
        [...nodes(o)].some(
          (n) =>
            n[0] === "el" &&
            new Set(n[3].map((a: string[]) => a[0])).size !== n[3].length,
        ),
    },
    "cdata-end-in-text": {
      kinds: ["norm-rejects"],
      applies: (_, o) =>
        [...nodes(o)].some((n) => n[0] === "t" && n[1].includes("]]>")),
    },
    "comment-double-hyphen": {
      kinds: ["norm-rejects"],
      applies: (_, o) =>
        [...nodes(o)].some(
          (n) => n[0] === "c" && (n[1].includes("--") || n[1].endsWith("-")),
        ),
    },
    "characters-outside-char": {
      // `norm-accepts`: libxml2 stops reading at U+0000 without an error, so a NUL after the root passes it.
      kinds: ["norm-rejects", "norm-accepts"],
      applies: (source) =>
        CHAR_OUTSIDE.test(source) || charReferenceOutsideChar(source),
    },
    "processing-instruction-target-delimiter": {
      kinds: ["norm-rejects"],
      applies: (source) => PI_TARGET_THEN_DELIMITER.test(source),
    },
    "public-literal-characters": {
      kinds: ["norm-rejects"],
      applies: (_, o) =>
        [...nodes(o)].some(
          (n) =>
            n[0] === "dt" &&
            n[2]?.[0] === "PUBLIC" &&
            !PUBID_CHAR.test(n[2][1].slice(1, -1)),
        ),
    },
    "processing-instruction-target-xml": {
      kinds: ["norm-rejects"],
      applies: (_, o) =>
        [...nodes(o)].some((n) => n[0] === "pi" && /^xml$/i.test(n[1])),
    },
    "ampersand-in-attribute-value": {
      kinds: ["norm-rejects"],
      applies: (_, o) =>
        [...nodes(o)].some(
          (n) =>
            (n[0] === "el" || n[0] === "xd") &&
            (n[0] === "el" ? n[3] : n[1]).some((a: string[]) =>
              a[1].replace(WELL_FORMED_REFERENCE, "").includes("&"),
            ),
        ),
    },
    "xml-declaration-contents": {
      kinds: ["norm-rejects"],
      applies: (_, o) =>
        [...nodes(o)].some(
          (n) =>
            n[0] === "xd" &&
            (!/^(version)(,encoding)?(,standalone)?$|^(version),(standalone)$/.test(
              n[1].map((a: string[]) => a[0]).join(","),
            ) ||
              n[1].some(
                ([name, literal]: string[]) =>
                  !XML_DECLARATION_VALUE[name]?.test(literal),
              )),
        ),
    },
    // libxml2 2.14+ stops checking after the root once an error was recorded (see `libxml`)
    // https://gitlab.gnome.org/GNOME/libxml2/-/commit/53050b1dd8277b7990f98482638d8f5dbf30a11b
    "error-hides-tail": {
      kinds: ["norm-accepts"],
      applies: (source) =>
        getLibxmlVersion() >= 21400 &&
        new RegExp(
          [
            // a colon in a tag, attribute or PI target name
            /<\/?[^ \t\r\n<>\/!?=]*:/,
            /<\?[^ \t\r\n?>]*:/,
            /[ \t\r\n][^ \t\r\n=<>'"\/]*:[^ \t\r\n=<>]*[ \t\r\n]*=/,
            // an entity that is not predefined
            // https://www.w3.org/TR/xml/#sec-predefined-ent
            /&(?!(?:lt|gt|amp|quot|apos);)[^;\s&<]*;/,
          ]
            .map((r) => r.source)
            .join("|"),
        ).test(source),
    },
    // https://gitlab.gnome.org/GNOME/libxml2/-/work_items/1243
    // https://gitlab.gnome.org/GNOME/libxml2/-/commit/a873191cd259a0e0c16c82026c1b4b11ed968966
    "start-tag-cr-mismatch": {
      kinds: ["norm-rejects", "tree", "ours-accepts"],
      applies: (source) =>
        getLibxmlVersion() >= 21400 &&
        // a start tag whose name is not a `QName` (a colon first or last, or two colons or more) and then a line break
        [...source.matchAll(/<([^\s<>\/!?]+)\r\n?/g)].some(([, name]) =>
          /^:|:$|:.*:/.test(name),
        ),
    },
    // the caller's job
    "byte-order-mark": {
      kinds: ["norm-accepts"],
      applies: (source) => source.startsWith("﻿"),
    },
  } as Record<string, Quirk>,
};

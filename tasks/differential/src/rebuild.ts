// Milestone 5: the formatter adequacy check, the parser's side.
//
// `rebuild(source, ast)` turns `ast-batch`'s output (our AST: spans and facts, nothing else) plus the source
// into the shape `@prettier/plugin-xml`'s printer reads (its `simplifyCST`). Run that printer on it and compare
// with the plugin on its own parse (`m5.ts`): a difference is a fact the AST lacks, or a decision a formatter makes
// (each is listed in `DECISIONS` below and in AGENTS.md).
//
// Offsets arrive as UTF-8 bytes and leave as UTF-16 units (what Chevrotain reports and Prettier slices by).
// Lines count `\n` only and columns are 1-based, as in `@xml-tools/parser`'s lexer.

type Span = [number, number];
type Ast = Record<string, any>;

/** The formatter decisions this rebuild makes from the source text, since the AST does not carry them. */
export const DECISIONS = {
  "chardata-split":
    "A Text node becomes SEA_WS (leading ( |\\t|\\n|\\r\\n)+) then TEXT (the rest), as the oracle's lexer does; a lone CR is TEXT.",
  "xml-decl-open":
    "XMLDeclOpen is `<?xml` plus the one whitespace character after it, read from the source.",
  "external-id-keywords":
    "SYSTEM / PUBLIC are exact upper case in both parsers, so they are written, not stored.",
  "equals-image": "EQUALS is always `=`; whitespace around it is not kept.",
};

let test: boolean = false;

export function rebuild(source: string, ast: Ast): Ast {
  if (test === false) {
    console.log(JSON.stringify(ast));
    test = true;
  }
  const bytes = Buffer.from(source, "utf8");
  // byte offset -> UTF-16 offset, for character boundaries
  const toUnit = new Uint32Array(bytes.length + 1);
  {
    let unit = 0;
    let byte = 0;
    for (const ch of source) {
      const width = Buffer.byteLength(ch);
      for (let i = 0; i < width; i++) toUnit[byte + i] = unit;
      byte += width;
      unit += ch.length;
    }
    toUnit[bytes.length] = unit;
  }
  // line starts: offsets after each `\n`
  const lineStarts = [0];
  for (let i = 0; i < source.length; i++)
    if (source[i] === "\n") lineStarts.push(i + 1);
  const lineOf = (offset: number): number => {
    let lo = 0;
    let hi = lineStarts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (lineStarts[mid] <= offset) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  };

  const unit = ([s, e]: Span): [number, number] => [toUnit[s], toUnit[e]];
  const slice = (span: Span): string => {
    const [s, e] = unit(span);
    return source.slice(s, e);
  };
  /** A Chevrotain location for the half-open UTF-16 range [s, e): endOffset is inclusive. */
  const loc = (s: number, e: number) => {
    const last = Math.max(s, e - 1);
    const startLine = lineOf(s);
    const endLine = lineOf(last);
    return {
      startOffset: s,
      endOffset: last,
      startLine: startLine + 1,
      endLine: endLine + 1,
      startColumn: s - lineStarts[startLine] + 1,
      endColumn: last - lineStarts[endLine] + 1,
    };
  };
  const locOf = (span: Span) => loc(...unit(span));
  const token = (type: string, image: string, s: number, e: number) => ({
    image,
    ...loc(s, e),
    tokenType: { name: type },
  });
  const tokenOf = (type: string, span: Span) => {
    const [s, e] = unit(span);
    return token(type, source.slice(s, e), s, e);
  };

  const attribute = (a: Ast) => ({
    name: "attribute",
    Name: slice(a.name),
    EQUALS: "=",
    STRING: `${a.value.quote}${slice(a.value.span)}${a.value.quote}`,
    location: locOf(a.span),
  });

  const chardata = (span: Span) => {
    const [s, e] = unit(span);
    const raw = source.slice(s, e);
    const lead = /^( |\t|\n|\r\n)+/.exec(raw)?.[0] ?? "";
    const out: Ast[] = [];
    if (lead)
      out.push({
        name: "chardata",
        SEA_WS: lead,
        TEXT: null,
        location: loc(s, s + lead.length),
      });
    if (raw.length > lead.length) {
      out.push({
        name: "chardata",
        SEA_WS: null,
        TEXT: raw.slice(lead.length),
        location: loc(s + lead.length, e),
      });
    }
    return out;
  };

  const content = (children: Ast[], span: Span) => {
    const c: Ast = {
      name: "content",
      CData: [],
      Comment: [],
      chardata: [],
      element: [],
      PROCESSING_INSTRUCTION: [],
      reference: [],
      location: locOf(span),
    };
    for (const child of children) {
      switch (child.k) {
        case "t":
          c.chardata.push(...chardata(child.span));
          break;
        case "r":
          c.reference.push(reference(child));
          break;
        case "c":
          c.Comment.push(tokenOf("Comment", child.span));
          break;
        case "cd":
          c.CData.push(tokenOf("CData", child.span));
          break;
        case "pi":
          c.PROCESSING_INSTRUCTION.push(
            tokenOf("PROCESSING_INSTRUCTION", child.span),
          );
          break;
        case "el":
          c.element.push(element(child));
          break;
        default:
          throw new Error(`unexpected ${child.k} in content`);
      }
    }
    return c;
  };

  const reference = (r: Ast) => {
    const image = slice(r.span);
    return {
      name: "reference",
      CharRef: image.startsWith("&#") ? image : null,
      EntityRef: image.startsWith("&#") ? null : image,
      location: locOf(r.span),
    };
  };

  const element = (el: Ast): Ast => {
    const [s, e] = unit(el.span);
    const startEnd = unit(el.start_tag)[1];
    const out: Ast = {
      name: "element",
      OPEN: "<",
      Name: slice(el.name),
      attribute: el.attributes.map(attribute),
      START_CLOSE: null,
      content: null,
      SLASH_OPEN: null,
      END_NAME: null,
      END: null,
      SLASH_CLOSE: null,
      location: loc(s, e),
    };
    if (el.self_closing) {
      out.SLASH_CLOSE = "/>";
      return out;
    }
    out.START_CLOSE = ">";
    // The content runs from after `>` to the end tag (or, with none, to the element's end).
    const contentEnd = el.end_tag ? unit(el.end_tag.span)[0] : e;
    out.content = content(el.children, [0, 0]);
    out.content.location = loc(startEnd, contentEnd);
    if (el.end_tag) {
      out.SLASH_OPEN = "</";
      out.END_NAME = slice(el.end_tag.name);
      out.END = ">";
    }
    return out;
  };

  const literal = (q: Ast) => `${q.quote}${slice(q.span)}${q.quote}`;

  const misc = (c: Ast) => ({
    name: "misc",
    Comment: c.k === "c" ? slice(c.span) : null,
    PROCESSING_INSTRUCTION: c.k === "pi" ? slice(c.span) : null,
    SEA_WS: null,
    location: locOf(c.span),
  });

  const document: Ast = {
    name: "document",
    docTypeDecl: null,
    element: null,
    misc: [],
    prolog: null,
    location: loc(0, source.length),
  };
  for (const child of ast.children) {
    switch (child.k) {
      case "xd": {
        const [s, e] = unit(child.span);
        document.prolog = {
          name: "prolog",
          XMLDeclOpen: source.slice(s, s + 6),
          attribute: child.attributes.map(attribute),
          SPECIAL_CLOSE: "?>",
          location: loc(s, e),
        };
        break;
      }
      case "dt": {
        const ext = child.external;
        document.docTypeDecl = {
          name: "docTypeDecl",
          DocType: "<!DOCTYPE",
          Name: slice(child.name),
          externalID:
            ext ?
              {
                name: "externalID",
                Public: ext.public ? "PUBLIC" : null,
                PubIDLiteral: ext.public ? literal(ext.public) : null,
                System: ext.public ? null : "SYSTEM",
                SystemLiteral: literal(ext.system),
                location: locOf(child.span),
              }
            : null,
          CLOSE: ">",
          location: locOf(child.span),
        };
        break;
      }
      case "el":
        document.element = element(child);
        break;
      case "c":
      case "pi":
        document.misc.push(misc(child));
        break;
      default:
        throw new Error(`unexpected ${child.k} at top level`);
    }
  }
  return document;
}

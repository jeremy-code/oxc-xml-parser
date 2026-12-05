// One input through every reader: ours, the oracle, the norm, and Prettier with the plugin at the pin.
//
//   node src/probe.ts '<a>x</a>'      the source as an argument (JSON escapes are not interpreted: use a real newline)
//   node src/probe.ts @file.xml       the source from a file
//   node src/probe.ts -               the source from stdin

import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import plugin from "@prettier/plugin-xml";
import { format } from "prettier";
import { compare, norm, oracle, ours, show } from "./oracle.ts";

const arg = process.argv[2];
if (arg === undefined) {
  console.error("usage: node probe.ts <source> | @<file> | -");
  process.exit(2);
}
const source =
  arg === "-" ? readFileSync(0, "utf8")
  : arg.startsWith("@") ? readFileSync(arg.slice(1), "utf8")
  : arg;

const [o] = ours([source]);
const reference = oracle(source);
const xmllint = spawnSync("xmllint", ["--noout", "-"], {
  input: source,
  encoding: "utf8",
});

console.log(`source: ${show(source)}`);
console.log(`ours:   ${o.ok ? show(o.sig) : o.error}`);
console.log(`oracle: ${reference.ok ? show(reference.sig) : reference.error}`);
console.log(
  `norm:   ${norm(source) ? "reads it" : "rejects it"} (xmllint: ${
    xmllint.error ? "not installed"
    : xmllint.status === 0 ? "ok"
    : xmllint.stderr.split("\n")[0]
  })`,
);
console.log(`diff:   ${compare(source, o).join(", ") || "none"}`);
try {
  const printed = await format(source, {
    parser: "xml",
    plugins: [plugin as any],
  });
  console.log(`prettier (plugin-xml, default options):\n${printed}`);
} catch (error) {
  console.log(`prettier: ${(error as Error).message.split("\n")[0]}`);
}

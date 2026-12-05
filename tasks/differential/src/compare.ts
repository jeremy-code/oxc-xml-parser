// What a parser change does to real files: this tree against `rev`, file by file.
//
//   node src/compare.ts <rev> <file>...
//
// Lists the files that now fail (parsed at `rev`), now parse (failed there), or read differently.
// A file that parsed and now fails is a regression to explain. `CARGO_ARGS` adds arguments to the cargo builds (for example `--ignore-rust-version`).

import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { ours } from "./oracle.ts";
import { ROOT_DIR } from "./constants.ts";

const [rev, ...files] = process.argv.slice(2);
if (!rev || files.length === 0) {
  console.error("usage: node compare.ts <rev> <file>...");
  process.exit(2);
}
const work = mkdtempSync(join(tmpdir(), "oxc-xml-compare-"));
const tree = join(work, "tree");

try {
  execFileSync("git", ["worktree", "add", "--detach", tree, rev], {
    cwd: ROOT_DIR,
    stdio: "ignore",
  });
  const build = (cwd: string, target: string) => {
    const run = spawnSync(
      "cargo",
      [
        "build",
        "-q",
        "-p",
        "sig",
        "--target-dir",
        target,
        ...(process.env.CARGO_ARGS?.split(" ").filter(Boolean) ?? []),
      ],
      { cwd, stdio: "inherit" },
    );
    if (run.status !== 0) {
      throw new Error(`cargo build -p sig failed in ${cwd}`);
    }
    return join(target, "debug/sig-batch");
  };
  const before = build(tree, join(work, "target-before"));
  const after = build(ROOT_DIR, join(work, "target-after"));

  const sources = files.map((f) => readFileSync(f, "utf8"));
  const was = ours(sources, before);
  const now = ours(sources, after);
  let changed = 0;
  files.forEach((file, i) => {
    const before = was[i];
    const after = now[i];
    if (before.ok && !after.ok) {
      console.log(`NOW FAILS    ${file}: ${after.error}`);
    } else if (!before.ok && after.ok) {
      console.log(`NOW PARSES   ${file} (was: ${before.error})`);
    } else if (
      before.ok &&
      after.ok &&
      JSON.stringify(before.sig) !== JSON.stringify(after.sig)
    ) {
      console.log(`READS DIFFERENTLY ${file}`);
    } else {
      return;
    }
    changed++;
  });
  console.log(`${files.length} files, ${changed} changed against ${rev}`);
  process.exitCode = changed ? 1 : 0;
} finally {
  try {
    execFileSync("git", ["worktree", "remove", "--force", tree], {
      cwd: ROOT_DIR,
      stdio: "ignore",
    });
  } catch {}
  rmSync(work, { recursive: true, force: true });
}

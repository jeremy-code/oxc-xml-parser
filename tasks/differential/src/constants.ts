import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

const PACKAGE_DIR = fileURLToPath(new URL("..", import.meta.url));
const ROOT_DIR = fileURLToPath(new URL("../../..", import.meta.url));
const PARSER_DIR = resolve(ROOT_DIR, "crates/oxc_xml_parser");
const BIN_DIR = resolve(ROOT_DIR, "target/debug/sig-batch");

export { PACKAGE_DIR, ROOT_DIR, PARSER_DIR, BIN_DIR };

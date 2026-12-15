#!/usr/bin/env node
// Copies shared/stress.ts into both React Native apps, so they draw the same scenes.
// `--check` fails if a copy differs instead.
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(here, "stress.ts"), "utf8");
const banner = "// Generated from benches/comparison/shared/stress.ts by shared/sync.mjs. Don't edit.\n";
let stale = false;
for (const app of ["react-native", "expo"]) {
  const out = join(here, "..", app, "src", "stress.ts");
  if (process.argv.includes("--check")) {
    let current = "";
    try { current = readFileSync(out, "utf8"); } catch {}
    if (current !== banner + source) { console.error(`${out} is out of date`); stale = true; }
  } else {
    mkdirSync(dirname(out), { recursive: true });
    writeFileSync(out, banner + source);
    console.log(out);
  }
}
process.exit(stale ? 1 : 0);

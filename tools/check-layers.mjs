#!/usr/bin/env node
// Checks workspace crate dependencies against the rules in tools/layers.json:
//
//   1. Every workspace crate is listed, so each new crate gets a deliberate place.
//   2. A crate depends only on workspace crates in a lower layer.
//   3. An execution-plane crate (one that ships in apps) never depends on a
//      development-plane crate, except as a dev-dependency.
//   4. A pure crate never depends on an OS SDK or GPU crate.
//
//   node tools/check-layers.mjs                       # checks `cargo metadata`
//   node tools/check-layers.mjs --metadata file.json  # checks saved metadata (tests)
//   node tools/check-layers.mjs --policy file.json    # uses another policy file (tests)
//
// No dependencies: runs on any Node 20+.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

/** Whether `name` matches a pattern that may end in `*`. */
function matches(name, pattern) {
  return pattern.endsWith("*") ? name.startsWith(pattern.slice(0, -1)) : name === pattern;
}

/**
 * Returns a list of rule violations, empty when the workspace follows the policy.
 * `metadata` is `cargo metadata --format-version 1 --no-deps` output.
 */
export function check(metadata, policy) {
  const errors = [];
  const members = new Set(metadata.workspace_members);
  const workspace = metadata.packages.filter((p) => members.has(p.id));
  const names = new Set(workspace.map((p) => p.name));

  for (const name of Object.keys(policy.crates)) {
    if (!names.has(name)) errors.push(`tools/layers.json lists ${name}, which is not a workspace crate`);
  }

  for (const pkg of workspace) {
    const rule = policy.crates[pkg.name];
    if (!rule) {
      errors.push(`${pkg.name} is not listed in tools/layers.json; give it a layer, plane and pure flag`);
      continue;
    }
    for (const dep of pkg.dependencies) {
      const dev = dep.kind === "dev";
      const target = policy.crates[dep.name];
      if (names.has(dep.name) && target) {
        if (!dev && target.layer >= rule.layer) {
          errors.push(`${pkg.name} (layer ${rule.layer}) depends on ${dep.name} (layer ${target.layer}); a crate may only depend on lower layers`);
        }
        if (!dev && rule.plane === "exec" && target.plane === "dev") {
          errors.push(`${pkg.name} ships in apps but depends on development-plane crate ${dep.name}; use a dev-dependency or move the code`);
        }
      }
      if (!dev && rule.pure && policy.forbidden_in_pure.some((p) => matches(dep.name, p))) {
        errors.push(`${pkg.name} is a pure crate but depends on ${dep.name}; OS SDK and GPU crates belong in host or renderer adapter crates`);
      }
    }
  }
  return errors;
}

function arg(name) {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const policy = JSON.parse(readFileSync(arg("--policy") ?? path.join(ROOT, "tools/layers.json"), "utf8"));
  const metaFile = arg("--metadata");
  const metadata = JSON.parse(
    metaFile
      ? readFileSync(metaFile, "utf8")
      : execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps", "--locked"], { cwd: ROOT, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }),
  );
  const errors = check(metadata, policy);
  if (errors.length) {
    for (const e of errors) console.error(`error: ${e}`);
    console.error(`\n${errors.length} dependency rule violation(s). See tools/layers.json and docs/architecture.md.`);
    process.exit(1);
  }
  console.log(`check-layers: ${metadata.workspace_members.length} workspace crate(s) follow tools/layers.json`);
}

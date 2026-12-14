#!/usr/bin/env node
// Checks workspace crate dependencies against the rules in tools/layers.json:
//
//   1. Every workspace crate is listed, so each new crate gets a deliberate place.
//   2. A crate depends only on workspace crates in a lower layer.
//   3. An execution-plane crate (one that ships in apps) never depends on a
//      development-plane crate, except as a dev-dependency.
//   4. A pure crate never depends on an OS SDK or GPU crate.
//   5. Every crate uses the workspace lints (which forbid unsafe code), except the
//      crates in `unsafe_exceptions`: those set unsafe_code = "deny" and hold at
//      most their allowed number of #[allow(unsafe_code)] items (ADR-0009).
//
//   node tools/check-layers.mjs                       # checks `cargo metadata`
//   node tools/check-layers.mjs --metadata file.json  # checks saved metadata (tests)
//   node tools/check-layers.mjs --policy file.json    # uses another policy file (tests)
//
// No dependencies: runs on any Node 20+.

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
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

/**
 * Rule 5. `crates` is a list of `{ name, manifest, sources }`: the crate's
 * Cargo.toml text and the text of each of its Rust source files.
 */
export function checkLints(crates, policy) {
  const errors = [];
  const exceptions = policy.unsafe_exceptions ?? {};
  const names = new Set(crates.map((c) => c.name));
  for (const name of Object.keys(exceptions)) {
    if (!names.has(name)) errors.push(`tools/layers.json lists an unsafe exception for ${name}, which is not a workspace crate`);
  }
  for (const { name, manifest, sources } of crates) {
    const workspaceLints = /^\[lints\]\s*\n\s*workspace\s*=\s*true/m.test(manifest);
    const exception = exceptions[name];
    if (!exception) {
      if (!workspaceLints) errors.push(`${name} must use the workspace lints: add [lints] workspace = true to its Cargo.toml`);
      continue;
    }
    if (!/^\[lints\.rust\][^[]*^unsafe_code\s*=\s*"deny"/ms.test(manifest)) {
      errors.push(`${name} has an unsafe exception but its Cargo.toml doesn't set [lints.rust] unsafe_code = "deny"`);
    }
    const allows = sources.reduce((n, src) => n + (src.match(/#\[allow\([^)]*\bunsafe_code\b[^)]*\)\]/g) ?? []).length, 0);
    if (allows > exception.max_allows) {
      errors.push(`${name} has ${allows} #[allow(unsafe_code)] item(s); ${exception.adr} allows ${exception.max_allows}`);
    }
  }
  return errors;
}

/** The text of every .rs file under `dir`. */
function rustSources(dir) {
  const out = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...rustSources(full));
    else if (entry.name.endsWith(".rs")) out.push(readFileSync(full, "utf8"));
  }
  return out;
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
  if (!metaFile) {
    const members = new Set(metadata.workspace_members);
    const crates = metadata.packages
      .filter((p) => members.has(p.id))
      .map((p) => ({ name: p.name, manifest: readFileSync(p.manifest_path, "utf8"), sources: rustSources(path.dirname(p.manifest_path)) }));
    errors.push(...checkLints(crates, policy));
  }
  if (errors.length) {
    for (const e of errors) console.error(`error: ${e}`);
    console.error(`\n${errors.length} rule violation(s). See tools/layers.json and docs/architecture.md.`);
    process.exit(1);
  }
  console.log(`check-layers: ${metadata.workspace_members.length} workspace crate(s) follow tools/layers.json`);
}

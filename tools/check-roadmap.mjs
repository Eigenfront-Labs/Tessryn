#!/usr/bin/env node
// Validates status/roadmap.json, the single source of truth for the project status shown
// on the website. With `--diff <base-ref>` it also fails when framework files changed since
// <base-ref> but status/roadmap.json did not.
//
//   node tools/check-roadmap.mjs
//   node tools/check-roadmap.mjs --diff origin/main
//
// No dependencies: runs on any Node 20+.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FILE = "status/roadmap.json";

// Paths whose change means the framework itself changed.
export const FRAMEWORK_PATHS = [/^crates\//, /^Cargo\.toml$/, /^Cargo\.lock$/, /^platform\//, /^schemas\//, /^tools\/(?!check-roadmap)/, /^examples\//, /^benches\//, /^tests\//, /^acceptance\//];

const RELEASE = ["planned", "in-progress", "done"];
const GATE = ["not-run", "blocked", "fail", "pass"];
const PACKAGE = ["not-started", "in-progress", "done"];
const DATE = /^\d{4}-\d{2}-\d{2}$/;

export function validate(s) {
  const errors = [];
  const err = (m) => errors.push(m);
  const nonEmpty = (v) => typeof v === "string" && v.trim().length > 0;

  if (s.schema_version !== 1) err(`schema_version must be 1, got ${JSON.stringify(s.schema_version)}`);
  if (!DATE.test(s.updated ?? "")) err(`updated must be YYYY-MM-DD`);
  if (!nonEmpty(s.summary)) err("summary is required");

  const releases = Array.isArray(s.releases) ? s.releases : (err("releases must be an array"), []);
  const ids = new Set();
  releases.forEach((r, i) => {
    for (const k of ["id", "version", "label", "title", "range", "scope", "gate"]) if (!nonEmpty(r[k])) err(`releases[${i}].${k} is required`);
    if (!RELEASE.includes(r.status)) err(`releases[${i}].status must be one of ${RELEASE.join(", ")}`);
    if (ids.has(r.id)) err(`duplicate release id ${r.id}`);
    ids.add(r.id);
  });
  const cur = releases.findIndex((r) => r.id === s.current_release);
  if (cur < 0) err(`current_release "${s.current_release}" is not a release id`);
  else {
    if (releases[cur].status !== "in-progress") err(`current release ${s.current_release} must be in-progress`);
    releases.forEach((r, i) => {
      if (i < cur && r.status !== "done") err(`release ${r.id} comes before the current release, so it must be done`);
      if (i > cur && r.status !== "planned") err(`release ${r.id} comes after the current release, so it must be planned`);
    });
  }

  (s.gates ?? err("gates is required") ?? []).forEach((g, i) => {
    for (const k of ["id", "area", "evidence_required"]) if (!nonEmpty(g[k])) err(`gates[${i}].${k} is required`);
    if (!GATE.includes(g.status)) err(`gate ${g.id}: status must be one of ${GATE.join(", ")}`);
    if (!Array.isArray(g.evidence)) err(`gate ${g.id}: evidence must be an array`);
    else if (g.status !== "not-run" && g.evidence.length === 0) err(`gate ${g.id} is ${g.status} but lists no evidence`);
  });

  const pkgIds = new Set();
  (s.work_packages ?? err("work_packages is required") ?? []).forEach((p, i) => {
    if (!/^B\d{2}$/.test(p.id ?? "")) err(`work_packages[${i}].id must look like B00`);
    if (!nonEmpty(p.name)) err(`work package ${p.id}: name is required`);
    if (!PACKAGE.includes(p.status)) err(`work package ${p.id}: status must be one of ${PACKAGE.join(", ")}`);
    if (p.status !== "not-started" && !nonEmpty(p.note)) err(`work package ${p.id} is ${p.status}, so it needs a note saying what exists`);
    pkgIds.add(p.id);
  });

  const log = Array.isArray(s.changelog) ? s.changelog : (err("changelog must be an array"), []);
  if (log.length === 0) err("changelog must have at least one entry");
  log.forEach((c, i) => {
    if (!DATE.test(c.date ?? "")) err(`changelog[${i}].date must be YYYY-MM-DD`);
    if (!nonEmpty(c.summary)) err(`changelog[${i}].summary is required`);
    if (!Array.isArray(c.packages)) err(`changelog[${i}].packages must be an array`);
    else c.packages.forEach((p) => pkgIds.has(p) || err(`changelog[${i}] names unknown work package ${p}`));
    if (i > 0 && c.date < log[i - 1].date) err(`changelog must be oldest first (entry ${i})`);
  });
  const last = log.at(-1);
  if (last && DATE.test(s.updated ?? "") && last.date > s.updated) err(`updated (${s.updated}) is older than the newest changelog entry (${last.date})`);
  return errors;
}

function changedFiles(base) {
  try {
    const out = execFileSync("git", ["diff", "--name-only", `${base}...HEAD`], { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    return out.split("\n").filter(Boolean);
  } catch (e) {
    throw new Error(`cannot diff against "${base}": ${String(e.stderr || e.message).trim().split("\n")[0]}`);
  }
}

function main(argv) {
  let status;
  try {
    status = JSON.parse(readFileSync(path.join(ROOT, FILE), "utf8"));
  } catch (e) {
    console.error(`${FILE}: ${e.message}`);
    return 1;
  }
  const errors = validate(status);
  for (const e of errors) console.error(`${FILE}: ${e}`);

  const i = argv.indexOf("--diff");
  if (i >= 0) {
    const base = argv[i + 1];
    if (!base) { console.error("--diff needs a base ref, e.g. origin/main"); return 2; }
    let files;
    try {
      files = changedFiles(base);
    } catch (e) {
      console.error(e.message);
      return 2;
    }
    const framework = files.filter((f) => FRAMEWORK_PATHS.some((re) => re.test(f)));
    if (framework.length && !files.includes(FILE)) {
      console.error(`Framework files changed since ${base} but ${FILE} did not:`);
      for (const f of framework) console.error(`  ${f}`);
      console.error(`Update ${FILE} (work packages, gates, changelog, updated) — see AGENTS.md "Roadmap status".`);
      console.error(`If the change really has no effect on project status, add the "no-roadmap-change" label to the pull request.`);
      errors.push("roadmap not updated");
    }
  }

  if (errors.length) return 1;
  console.log(`${FILE}: ok (current release: ${status.current_release})`);
  return 0;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) process.exit(main(process.argv.slice(2)));

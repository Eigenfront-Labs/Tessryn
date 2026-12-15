#!/usr/bin/env node
// Wraps one B02 spike report with where and how it ran, for benches/spikes/renderer/.
//
//   node tools/spike-record.mjs --kind emulator --device "Pixel 9 (sdk_gphone64_arm64)" \
//     --os "Android 15" --report report.json --step "launch" --step "home" > out.json
//
// --kind is device, emulator, simulator or desktop. Only `device` runs can count as
// evidence for the device gates (M1, M4); the others are recorded as what they are.
// No dependencies: runs on any Node 20+.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const KINDS = ["device", "emulator", "simulator", "desktop"];

/** The version of `name` in a Cargo.lock, or null. */
export function lockedVersion(lock, name) {
  const m = lock.match(new RegExp(`\\[\\[package\\]\\]\\nname = "${name}"\\nversion = "([^"]+)"`));
  return m ? m[1] : null;
}

/** Builds the record, or throws with what's wrong with the arguments. */
export function record({ kind, device, os, steps, report, date, build }) {
  if (!KINDS.includes(kind)) throw new Error(`--kind must be one of ${KINDS.join(", ")}`);
  if (!device || !os) throw new Error("--device and --os are required");
  if (!report || typeof report !== "object" || !["0.1", "0.2", "0.3"].includes(report.report_version)) {
    throw new Error("the report isn't a tessryn-spike report (report_version 0.1, 0.2 or 0.3)");
  }
  return {
    spike: "B02",
    date,
    kind,
    counts_as_device_evidence: kind === "device",
    device: { name: device, os },
    steps,
    build,
    report,
  };
}

function args(argv) {
  const out = { steps: [] };
  for (let i = 0; i < argv.length; i += 2) {
    const [flag, value] = [argv[i], argv[i + 1]];
    if (value === undefined) throw new Error(`${flag} needs a value`);
    if (flag === "--step") out.steps.push(value);
    else if (["--kind", "--device", "--os", "--report"].includes(flag)) out[flag.slice(2)] = value;
    else throw new Error(`unknown argument ${flag}`);
  }
  return out;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const a = args(process.argv.slice(2));
    const git = (...g) => execFileSync("git", g, { cwd: ROOT, encoding: "utf8" }).trim();
    const lock = readFileSync(path.join(ROOT, "Cargo.lock"), "utf8");
    const build = {
      source_revision: git("rev-parse", "HEAD"),
      source_dirty: git("status", "--porcelain").length > 0,
      rustc: execFileSync("rustc", ["--version"], { cwd: ROOT, encoding: "utf8" }).trim(),
      wgpu: lockedVersion(lock, "wgpu"),
      winit: lockedVersion(lock, "winit"),
    };
    const report = JSON.parse(readFileSync(a.report ?? "", "utf8"));
    const date = new Date().toISOString().slice(0, 10);
    process.stdout.write(JSON.stringify(record({ ...a, report, date, build }), null, 2) + "\n");
  } catch (e) {
    console.error(`spike-record: ${e.message}`);
    process.exit(2);
  }
}

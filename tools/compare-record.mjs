#!/usr/bin/env node
// Records one framework-comparison run (benches/comparison/): reassembles the report a
// comparison app printed as `TSTRESS <id> <part>/<parts> <text>` lines, summarizes each
// scene the way tessryn-spike's stress reports do (nearest-rank percentiles, frames per
// second over the scene's 3 seconds, dropped frames over 1.5 refresh intervals), and
// adds the device.
//
//   node tools/compare-record.mjs --has-report FILE   (exit 0 once FILE holds a report)
//   node tools/compare-record.mjs --log FILE --kind desktop|simulator|emulator|device
//     --device NAME --os OS --target mac|ios-sim|android --build release|debug
//     [--refresh HZ] [--adapter NAME] > report.json

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

export const SCENE_SECONDS = 3;

/** Nearest-rank percentile of sorted values, or null for none (report.rs). */
export function percentile(sorted, p) {
  if (sorted.length === 0) return null;
  const rank = Math.ceil((p / 100) * sorted.length);
  return sorted[Math.min(Math.max(rank, 1), sorted.length) - 1];
}

/** The report text from `TSTRESS` lines in a log: the last complete set. */
export function reassemble(log) {
  const sets = new Map();
  for (const line of log.split("\n")) {
    const m = line.match(/TSTRESS (\S+) (\d+)\/(\d+) (.*?)\s*$/);
    if (!m) continue;
    const [, id, part, parts, raw] = m;
    // React Native's console.error also logs a copy with ", stack:" and a stack
    // trace appended, sometimes cut short: keep the longest clean copy of each part.
    const text = raw.replace(/, stack:.*$/, "");
    if (!sets.has(id)) sets.set(id, { parts: Number(parts), texts: new Map() });
    const texts = sets.get(id).texts;
    if ((texts.get(Number(part)) ?? "").length < text.length) texts.set(Number(part), text);
  }
  const complete = [...sets.values()].filter((s) => s.texts.size === s.parts);
  if (complete.length === 0) return null;
  const last = complete.at(-1);
  return Array.from({ length: last.parts }, (_, i) => last.texts.get(i + 1)).join("");
}

/** One scene's summary, from the intervals and work samples the app measured. */
export function summarize(scene, refreshHz) {
  const hz = refreshHz > 0 ? refreshHz : 60;
  const sorted = [...scene.intervals].sort((a, b) => a - b);
  const work = [...scene.work].sort((a, b) => a - b);
  const frames = scene.work.length;
  return {
    name: scene.name,
    available: scene.available !== false && frames > 0,
    partial: Boolean(scene.partial),
    frames: {
      frames,
      intervals: sorted.length,
      p50_ms: percentile(sorted, 50),
      p95_ms: percentile(sorted, 95),
      p99_ms: percentile(sorted, 99),
      max_ms: sorted.at(-1) ?? null,
    },
    fps: frames / SCENE_SECONDS,
    dropped: sorted.filter((i) => i > 1500 / hz).length,
    work: { samples: work.length, p50_ms: percentile(work, 50), p95_ms: percentile(work, 95), max_ms: work.at(-1) ?? null },
    pauses: scene.pauses ?? 0,
    errors: scene.errors ?? [],
  };
}

/** The recorded report for an app's raw report. */
export function record(app, opts) {
  return {
    comparison: "B02 framework comparison",
    date: opts.date,
    framework: app.framework,
    version: app.version,
    versions: Object.fromEntries(Object.entries({ react_native: app.react_native, skia: app.skia }).filter(([, v]) => v)),
    renderer: app.renderer,
    timing: app.timing,
    build: opts.build,
    kind: opts.kind,
    counts_as_device_evidence: opts.kind === "device",
    target: opts.target,
    device: { name: opts.device, os: opts.os, adapter: opts.adapter ?? null },
    width: app.width,
    height: app.height,
    scale: app.scale,
    refresh_hz: opts.refresh ?? null,
    scenes: app.scenes.map((s) => summarize(s, opts.refresh ?? 60)),
  };
}

function main() {
  const args = process.argv.slice(2);
  if (args[0] === "--has-report") process.exit(reassemble(readFileSync(args[1], "utf8")) ? 0 : 1);
  const get = (k) => {
    const i = args.indexOf(`--${k}`);
    return i < 0 ? undefined : args[i + 1];
  };
  for (const k of ["log", "kind", "device", "os", "target", "build"]) {
    if (!get(k)) throw new Error(`--${k} is required`);
  }
  const text = reassemble(readFileSync(get("log"), "utf8"));
  if (!text) throw new Error(`no complete TSTRESS report in ${get("log")}`);
  const app = JSON.parse(text);
  const out = record(app, {
    date: new Date().toISOString().slice(0, 10),
    kind: get("kind"),
    device: get("device"),
    os: get("os"),
    target: get("target"),
    build: get("build"),
    refresh: get("refresh") ? Number(get("refresh")) : null,
    adapter: get("adapter"),
  });
  process.stdout.write(JSON.stringify(out, null, 2) + "\n");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();

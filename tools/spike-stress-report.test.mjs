import assert from "node:assert/strict";
import { test } from "node:test";
import { build, deviceName, droppedShare, esc, findRuns, fmt, median } from "./spike-stress-report.mjs";

test("helpers format, escape and summarize", () => {
  assert.equal(esc('<a href="x">&'), "&lt;a href=&quot;x&quot;&gt;&amp;");
  assert.equal(fmt(1.25, 1), "1.3");
  assert.equal(fmt(null), "–");
  assert.equal(fmt(undefined), "–");
  assert.equal(fmt(Number.NaN), "–");
  assert.equal(median([3, 1, 2]), 2);
  assert.equal(median([4, 1, 3, 2]), 2.5);
  assert.equal(median([]), null);
  assert.equal(droppedShare({ dropped: 3, frames: { intervals: 12 } }), 0.25);
  assert.equal(droppedShare({ dropped: 0, frames: { intervals: 0 } }), null);
});

test("devices get readable names", () => {
  assert.equal(deviceName({ kind: "desktop", device: { name: "Apple M4 Mac" } }), "Apple M4 Mac");
  assert.equal(deviceName({ kind: "simulator", device: { name: "iPhone 16 Pro" } }), "iPhone 16 Pro simulator");
  assert.equal(deviceName({ kind: "emulator", device: { name: "Google x" } }), "Android emulator (Google x)");
});

test("runs pair each device's cpu and vello_gpu reports for one day", () => {
  const files = [
    "2026-12-15-macos-apple-m4-cpu-stress.json",
    "2026-12-15-macos-apple-m4-vello_gpu-stress.json",
    "2026-12-15-ios-simulator-x-vello_gpu-stress.json",
    "2026-12-14-macos-apple-m4-cpu-stress.json",
    "2026-12-15-macos-apple-m4-vello_gpu.json",
  ];
  assert.deepEqual(findRuns(files, "2026-12-15"), [
    {
      slug: "macos-apple-m4",
      cpu: "2026-12-15-macos-apple-m4-cpu-stress.json",
      vello_gpu: "2026-12-15-macos-apple-m4-vello_gpu-stress.json",
    },
  ]);
});

function scene(name, available, fps) {
  return {
    name,
    available,
    fps: available ? fps : null,
    frames: { frames: 10, intervals: 9, p95_ms: 20, max_ms: 30 },
    dropped: 1,
    work: { p50_ms: 2 },
    redrawn: available ? 0.5 : null,
    pauses: 0,
    offscreen: available ? { p50_ms: fps ? 1000 / fps : 1 } : null,
    correctness: null,
    errors: [],
  };
}

function record(kind, renderer) {
  const names = ["shapes-500", "change-two-objects", "change-full-screen", "change-everything", "vello-gpu-extras"];
  return {
    kind,
    device: { name: "Test Mac", os: "macOS 1" },
    report: {
      adapter: { name: "GPU", backend: "Metal" },
      lifecycle: { resumed: 1, suspended: 0, resized: 0, frames_skipped: 0 },
      errors: [],
      renderers: [{ errors: [] }],
      stress: {
        refresh_hz: 120,
        width: 10,
        height: 20,
        scale: 2,
        scenes: names.map((n) => scene(n, renderer === "vello_gpu" || n !== "vello-gpu-extras", renderer === "cpu" ? 5 : 120)),
      },
    },
  };
}

test("the report shows every scene, both renderers and the limits", () => {
  const html = build([{ slug: "macos-test", cpuReport: record("desktop", "cpu"), gpuReport: record("desktop", "vello_gpu") }], "2026-12-15");
  assert.match(html, /^<!DOCTYPE html>/);
  assert.match(html, /Hard-core renderer test/);
  assert.match(html, /display limit 120 fps/);
  assert.match(html, /No Vello: can't draw this scene/);
  assert.match(html, /Not evidence for phones or gates/);
  assert.match(html, />24×</, "median speed-up of 120 fps vs 5 fps scenes");
  for (const n of ["shapes-500", "change-two-objects", "vello-gpu-extras"]) assert.ok(html.includes(n), n);
});

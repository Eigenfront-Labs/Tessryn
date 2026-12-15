import assert from "node:assert/strict";
import { test } from "node:test";
import { build, droppedShare, groupRuns, held, normalize, softwareGpu, standing, verdicts } from "./compare-report.mjs";

const scene = (name, fps, extra = {}) => ({
  name,
  available: true,
  partial: false,
  fps,
  dropped: 0,
  frames: { frames: Math.round(fps * 3), intervals: Math.round(fps * 3) - 1, p50_ms: 1000 / fps, p95_ms: 1200 / fps },
  work: { p50_ms: 1 },
  ...extra,
});

const tessrynRec = (kind, fps) => ({
  kind,
  device: { name: "Phone X", os: "Android 14" },
  report: { adapter: { name: "GPU 1" }, stress: { refresh_hz: null, width: 1080, height: 2400, scale: 2.625, scenes: [scene("a", fps), scene("b", 30)] } },
});

const otherRec = (framework, kind, fps, extra = {}) => ({
  framework,
  version: "1.0",
  versions: {},
  renderer: "r",
  timing: "t",
  build: "release",
  kind,
  device: { name: "Phone X", os: "Android 14", adapter: null },
  width: 400,
  height: 800,
  scale: 2.5,
  refresh_hz: 60,
  scenes: [scene("a", fps), scene("b", 45, extra)],
});

test("held means 97% of the display rate with at most 2% dropped, and never partial", () => {
  assert.equal(held(scene("a", 59), 60), true);
  assert.equal(held(scene("a", 57), 60), false);
  assert.equal(held(scene("a", 60, { dropped: 10 }), 60), false, "10 of 179 dropped is over 2%");
  assert.equal(held(scene("a", 60, { partial: true }), 60), false);
  assert.equal(held(scene("a", 60, { available: false }), 60), false);
  assert.equal(droppedShare({ frames: { intervals: 0 }, dropped: 0 }), null);
});

test("both sources normalize to one shape", () => {
  const t = normalize(tessrynRec("device", 60), "tessryn");
  assert.equal(t.refresh, 60);
  assert.equal(t.refreshKnown, false);
  assert.equal(t.pixels, "1080 × 2400 px");
  assert.equal(t.adapter, "GPU 1");
  const f = normalize(otherRec("flutter", "device", 50), "flutter");
  assert.equal(f.pixels, "1000 × 2000 px");
  assert.equal(f.version, "1.0");
});

test("runs group by device kind, in report order, only where Tessryn ran", () => {
  const runs = [
    normalize(otherRec("flutter", "device", 50), "flutter"),
    normalize(tessrynRec("device", 60), "tessryn"),
    normalize(tessrynRec("desktop", 120), "tessryn"),
    normalize(otherRec("flutter", "emulator", 50), "flutter"),
  ];
  const g = groupRuns(runs);
  assert.deepEqual(g.map((d) => d.kind), ["desktop", "device"]);
  assert.deepEqual([...g[1].runs.keys()], ["flutter", "tessryn"]);
});

test("standing compares Tessryn with the fastest other framework, skipping partial scenes", () => {
  const [d] = groupRuns([
    normalize(tessrynRec("device", 60), "tessryn"),
    normalize(otherRec("flutter", "device", 40), "flutter"),
    normalize(otherRec("expo", "device", 59, { partial: true }), "expo"),
  ]);
  const st = standing(d, ["a", "b"]);
  assert.equal(st[0].verdict, "level", "60 against Expo's 59 is within 3%");
  assert.equal(st[0].best.r.framework, "expo");
  assert.equal(st[1].best.r.framework, "flutter", "Expo's partial b doesn't count");
  assert.equal(st[1].verdict, "behind", "30 against 45");
  const [alone] = groupRuns([normalize(tessrynRec("desktop", 60), "tessryn")]);
  assert.equal(standing(alone, ["a"])[0].verdict, "alone");
});

test("the report and its findings come from the data", () => {
  const devices = groupRuns([
    normalize(tessrynRec("device", 60), "tessryn"),
    normalize(otherRec("flutter", "device", 40), "flutter"),
  ]);
  const v = verdicts(devices, ["a", "b"]);
  assert.match(v, /Tessryn 1 · Flutter 0/);
  assert.match(v, /ahead on 1, level \(within 3%\) on 0 and behind on 1/);
  const html = build(devices, "2026-12-15");
  assert.match(html, /Tessryn vs Flutter, React Native and Expo/);
  assert.match(html, /not run/, "React Native and Expo have no runs here");
  assert.ok(!/NaN|undefined/.test(html), "no missing values leak into the page");
});

test("debug builds never count as the fastest, and software GPUs are recognized", () => {
  const [d] = groupRuns([
    normalize(tessrynRec("simulator", 50), "tessryn"),
    normalize({ ...otherRec("flutter", "simulator", 60), build: "debug" }, "flutter"),
  ]);
  assert.equal(standing(d, ["a"])[0].verdict, "alone");
  assert.equal(softwareGpu("llvmpipe (LLVM 19.1.7, 128 bits)"), true);
  assert.equal(softwareGpu("Adreno (TM) 618"), false);
  assert.equal(softwareGpu(null), false);
});

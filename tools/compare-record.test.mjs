import assert from "node:assert/strict";
import { test } from "node:test";
import { percentile, reassemble, record, summarize } from "./compare-record.mjs";

test("percentiles use nearest rank, like report.rs", () => {
  const v = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
  assert.equal(percentile(v, 50), 5);
  assert.equal(percentile(v, 95), 10);
  assert.equal(percentile(v, 1), 1);
  assert.equal(percentile([], 50), null);
});

test("reports are reassembled from log lines, ignoring prefixes and broken sets", () => {
  const log = [
    "12-15 10:00:00.000 E ReactNativeJS: TSTRESS a 1/2 {\"x\":",
    "noise",
    "flutter: TSTRESS b 2/2 2}",
    "flutter: TSTRESS b 1/2 {\"y\":",
    "TSTRESS c 1/3 never finished",
  ].join("\n");
  assert.equal(reassemble(log), '{"y":2}');
  assert.equal(reassemble("nothing here"), null);
  const rn = [
    "TSTRESS r 1/2 {\"long\":\"abcdef",
    "console.error: TSTRESS r 1/2 {\"long\":\"abc, stack:",
    "console.error: TSTRESS r 2/2 \"}, stack:",
    "TSTRESS r 2/2 \"}",
  ].join("\n");
  assert.equal(reassemble(rn), '{"long":"abcdef"}', "React Native's cut-short copies are ignored");
});

test("scenes are summarized like tessryn-spike's stress reports", () => {
  const s = summarize({ name: "shapes-500", intervals: [16, 17, 30, 8], work: [1, 2, 3, 4, 5], pauses: 1 }, 60);
  assert.equal(s.frames.frames, 5);
  assert.equal(s.frames.intervals, 4);
  assert.equal(s.frames.p50_ms, 16);
  assert.equal(s.frames.max_ms, 30);
  assert.equal(s.fps, 5 / 3);
  assert.equal(s.dropped, 1, "only 30 ms is over 1.5 refreshes at 60 Hz");
  assert.equal(s.work.p95_ms, 5);
  assert.equal(s.pauses, 1);
  assert.equal(summarize({ name: "x", intervals: [16], work: [1, 1] }, 120).dropped, 1, "16 ms is over 12.5 ms at 120 Hz");
  assert.equal(summarize({ name: "x", intervals: [], work: [], available: true }, 60).available, false, "no frames means it didn't run");
});

test("a record says what ran where", () => {
  const r = record(
    { framework: "flutter", version: "3.44.0", renderer: "CustomPainter", timing: "ticker", width: 400, height: 800, scale: 3, scenes: [{ name: "images", intervals: [16], work: [1, 1], partial: true }] },
    { date: "2026-12-15", kind: "device", device: "Phone", os: "Android 14", target: "android", build: "release", refresh: 60 },
  );
  assert.equal(r.counts_as_device_evidence, true);
  assert.equal(r.scenes[0].partial, true);
  assert.deepEqual(r.versions, {});
  assert.equal(r.device.name, "Phone");
});

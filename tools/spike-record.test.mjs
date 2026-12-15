// Tests for tools/spike-record.mjs. Run with: node --test tools/*.test.mjs
import assert from "node:assert/strict";
import test from "node:test";
import { lockedVersion, record } from "./spike-record.mjs";

const report = { report_version: "0.1", platform: "android" };
const base = { kind: "emulator", device: "Pixel 9", os: "Android 15", steps: ["launch"], report, date: "2026-12-15", build: {} };

test("only a real device run counts as device evidence", () => {
  assert.equal(record(base).counts_as_device_evidence, false);
  assert.equal(record({ ...base, kind: "device" }).counts_as_device_evidence, true);
  assert.deepEqual(record(base).device, { name: "Pixel 9", os: "Android 15" });
});

test("bad kinds, missing fields and foreign reports are refused", () => {
  assert.throws(() => record({ ...base, kind: "phone" }), /--kind/);
  assert.throws(() => record({ ...base, os: undefined }), /required/);
  assert.throws(() => record({ ...base, report: { report_version: "9" } }), /tessryn-spike report/);
  assert.equal(record({ ...base, report: { report_version: "0.2" } }).report.report_version, "0.2");
  assert.equal(record({ ...base, report: { report_version: "0.3" } }).report.report_version, "0.3");
});

test("versions come from the lock file's exact package entry", () => {
  const lock = '[[package]]\nname = "wgpu-core"\nversion = "1.0.0"\n\n[[package]]\nname = "wgpu"\nversion = "30.0.2"\n';
  assert.equal(lockedVersion(lock, "wgpu"), "30.0.2");
  assert.equal(lockedVersion(lock, "winit"), null);
});

// Tests for tools/check-layers.mjs. Run with: node --test tools/*.test.mjs
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
import test from "node:test";
import { check } from "./check-layers.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));

const policy = {
  version: 1,
  crates: {
    "x-types": { layer: 0, plane: "exec", pure: true },
    "x-core": { layer: 2, plane: "exec", pure: true },
    "x-tools": { layer: 5, plane: "dev", pure: false },
  },
  forbidden_in_pure: ["wgpu", "objc2-*"],
};

function pkg(name, deps = []) {
  return { id: `id:${name}`, name, dependencies: deps.map(([n, kind = null]) => ({ name: n, kind })) };
}

function meta(...packages) {
  return { workspace_members: packages.map((p) => p.id), packages };
}

test("a workspace that follows the rules passes", () => {
  const m = meta(pkg("x-types"), pkg("x-core", [["x-types"], ["serde"]]), pkg("x-tools", [["x-core"], ["wgpu"]]));
  assert.deepEqual(check(m, policy), []);
});

test("depending on a same or higher layer fails", () => {
  const errors = check(meta(pkg("x-types", [["x-core"]]), pkg("x-core"), pkg("x-tools")), policy);
  assert.equal(errors.length, 1);
  assert.match(errors[0], /x-types \(layer 0\) depends on x-core \(layer 2\)/);
});

test("an app crate depending on a development-plane crate fails", () => {
  const errors = check(meta(pkg("x-types"), pkg("x-core", [["x-tools"]]), pkg("x-tools")), policy);
  assert.ok(errors.some((e) => /ships in apps but depends on development-plane crate x-tools/.test(e)));
});

test("dev-dependencies may cross planes and layers", () => {
  const m = meta(pkg("x-types"), pkg("x-core", [["x-tools", "dev"]]), pkg("x-tools"));
  assert.deepEqual(check(m, policy), []);
});

test("a pure crate depending on a GPU or OS SDK crate fails, including wildcard patterns", () => {
  const errors = check(meta(pkg("x-types", [["objc2-foundation"]]), pkg("x-core", [["wgpu"]]), pkg("x-tools")), policy);
  assert.equal(errors.length, 2);
  assert.ok(errors.every((e) => /is a pure crate but depends on/.test(e)));
});

test("an unlisted workspace crate fails, and so does a listed crate that doesn't exist", () => {
  const errors = check(meta(pkg("x-types"), pkg("x-core"), pkg("x-new")), policy);
  assert.ok(errors.some((e) => /x-new is not listed/.test(e)));
  assert.ok(errors.some((e) => /lists x-tools, which is not a workspace crate/.test(e)));
});

test("the CLI exits non-zero on the forbidden-dependency fixture", () => {
  const fixture = path.join(HERE, "fixtures/layers/forbidden-dependency.json");
  const fixturePolicy = path.join(HERE, "fixtures/layers/policy.json");
  assert.throws(
    () => execFileSync(process.execPath, [path.join(HERE, "check-layers.mjs"), "--metadata", fixture, "--policy", fixturePolicy], { stdio: "pipe" }),
    (e) => e.status === 1 && /pure crate but depends on wgpu/.test(String(e.stderr)),
  );
  // The fixture's own policy is otherwise valid: only the wgpu edge is wrong.
  assert.equal(check(JSON.parse(readFileSync(fixture, "utf8")), JSON.parse(readFileSync(fixturePolicy, "utf8"))).length, 1);
});

test("the real workspace follows tools/layers.json", () => {
  const out = execFileSync(process.execPath, [path.join(HERE, "check-layers.mjs")], { encoding: "utf8" });
  assert.match(out, /follow tools\/layers\.json/);
});

test("rule 5: crates use the workspace lints unless they hold a listed unsafe exception", async () => {
  const { checkLints } = await import("./check-layers.mjs");
  const lints = { unsafe_exceptions: { host: { adr: "ADR-0009", max_allows: 1 } } };
  const ok = '[package]\nname = "a"\n\n[lints]\nworkspace = true\n';
  const deny = '[package]\nname = "host"\n\n[lints.rust]\nunsafe_code = "deny"\n';
  const one = "#[allow(unsafe_code)]\n#[unsafe(no_mangle)]\nfn android_main() {}\n";
  assert.deepEqual(checkLints([{ name: "a", manifest: ok, sources: [] }, { name: "host", manifest: deny, sources: [one] }], lints), []);
  assert.match(checkLints([{ name: "a", manifest: '[package]\nname = "a"\n', sources: [] }], {})[0], /workspace lints/);
  assert.match(checkLints([{ name: "host", manifest: '[lints.rust]\nunsafe_code = "allow"\n', sources: [] }], lints)[0], /unsafe_code = "deny"/);
  assert.match(checkLints([{ name: "host", manifest: deny, sources: [one, "#[allow(dead_code, unsafe_code)]"] }], lints)[0], /2 #\[allow\(unsafe_code\)\] item\(s\); ADR-0009 allows 1/);
  assert.match(checkLints([], lints)[0], /not a workspace crate/);
});

# Contributing to Tessryn

For a bug report, include the target platform, Rust version, reproduction steps, and expected and observed behavior. Discuss changes to public APIs or dependency boundaries in an issue before implementing them.

Keep pull requests focused. Explain the behavior change, include regression coverage where applicable, and list the checks you ran. For platform-specific changes, identify the device or simulator used.

## Local checks

Run these from the repository root using Rust 1.100.1, the version used in CI.

```sh
cargo +1.100.1 fmt --all -- --check
cargo +1.100.1 clippy --workspace --all-targets --locked -- -D warnings
cargo +1.100.1 test --workspace --locked
RUSTDOCFLAGS="-D warnings" cargo +1.100.1 doc --workspace --no-deps --locked
```

The repository tools are tested with Node 20 or newer. The layer check fails when a crate breaks the dependency rules in `tools/layers.json` (see `docs/architecture.md`).

```sh
node --test tools/*.test.mjs
node tools/check-layers.mjs
```

The acceptance verifier runs the requirements in `acceptance/manifest.json` and prints a readable report (add `--json` for the machine-readable one). Exit 3 means some requirements are blocked or not run (the device checks, for now); exit 1 means one failed. Report its result in the pull request.

```sh
cargo run -p tessryn-cli -- verify
```

## Device spike (B02)

The spike draws with one renderer per run: `vello_gpu` (the default), `vello` (Vello's compute renderer) or `rects` (the spike's own rectangle path). It checks the renderer against the CPU reference offscreen, times it, then draws every window frame with it through background, resume and rotation where the platform allows. Each script builds, installs, runs the app and saves one report per renderer in `benches/spikes/renderer/`:

```sh
platform/macos-spike/run.sh
platform/ios-spike/run.sh        # a booted iOS simulator
platform/android-spike/run.sh    # the one device or emulator adb sees
SPIKE_RENDERER=vello platform/macos-spike/run.sh
```

The hard-core renderer test (ADR-0005) plays 12 animated, full-screen stress scenes, 3 seconds of drawing each, with `cpu` (Tessryn's CPU renderer, no Vello) or `vello_gpu`, and the phone scripts wait for the suite before backgrounding. `node tools/spike-stress-report.mjs --pdf` turns that day's reports into `benches/spikes/renderer/stress-report/report.pdf`; `SPIKE_SNAPSHOTS` makes the macOS run write the pictures it uses (as BMP: convert them to PNG with `sips -s format png -Z 512` into `stress-report/pictures/`):

```sh
SPIKE_SUITE=stress SPIKE_RENDERER=vello_gpu SPIKE_SNAPSHOTS=/tmp/snaps platform/macos-spike/run.sh
SPIKE_SUITE=stress SPIKE_RENDERER=cpu platform/ios-spike/run.sh
node tools/spike-stress-report.mjs --pdf
```

If adb lists the same phone twice (wireless debugging can show it by IP and by name), pick one with `ANDROID_SERIAL=<serial from adb devices> platform/android-spike/run.sh`.

The framework comparison plays the same 12 scenes in Flutter, bare React Native (Views) and Expo (Skia) apps under `benches/comparison/`, so Tessryn's `vello_gpu` stress runs can be compared with them. `benches/comparison/shared/stress.ts` is the scene code for both JavaScript apps (copy it in with `node benches/comparison/shared/sync.mjs`; `--check` fails if a copy is stale), and `flutter/lib/` is its Dart port. Each run builds, installs and launches an app, reads its report back from the device log and records it in `benches/comparison/results/`; `tools/compare-report.mjs` turns that day's runs into `benches/comparison/report/report.pdf`. The apps need Flutter, Bun, CocoaPods, Xcode and the Android SDK; React Native and Expo run on Android and the iOS simulator, Flutter also on the Mac:

```sh
benches/comparison/run.sh flutter|react-native|expo android|ios-sim|mac [--no-build]
node tools/compare-report.mjs --pdf
```

They need `rustup target add aarch64-apple-ios-sim aarch64-linux-android`, Xcode, and the Android SDK and NDK (`tessryn doctor` checks these). Reports from emulators and simulators say `counts_as_device_evidence: false`; only a real phone's report can count toward gates M1 and M4.

## Writing tests

Every change to a crate comes with tests that would fail if the change broke. Pick the kind that fits:

| Kind | Where | Use it for |
|---|---|---|
| Unit test | a `#[cfg(test)] mod tests` at the bottom of the source file | private helpers the public API can't reach |
| Behaviour test | `crates/<crate>/tests/*.rs` | anything a user of the crate can do; most tests belong here |
| Seeded random test | `crates/<crate>/tests/random_*.rs` or a loop over fixed seeds | rules that must hold for every input: compare against a simple model after every step |
| Fixture or golden test | `schemas/v0.1/fixtures/`, `crates/<crate>/tests/golden/` | JSON contracts and generated files: one file per case, with its expected result |

Some rules:

- Test through the public API where you can, so refactors don't break tests.
- Random tests use fixed seeds and print the seed on failure, so every failure reproduces. Don't use the system clock or an unseeded random source.
- Test the edges: empty input, zero, NaN, the exact boundary of a rule, a stale or unknown ID.
- Never weaken, skip or delete a test to make a change pass (see `AGENTS.md`).

CI enforces this in three ways:

- **Coverage.** The `coverage` job fails if total line coverage falls below the floor in `.github/workflows/ci.yml`. The B02 spike's window and GPU files (`app.rs`, `gpu.rs`, `vello_gpu.rs`, `strips_gpu.rs`, `cpu_gpu.rs`) are left out, since they need a real window and GPU and the device scripts test them. Check locally with `cargo llvm-cov --workspace --summary-only --ignore-filename-regex 'tessryn-spike/src/(app|gpu|vello_gpu|strips_gpu|cpu_gpu)\.rs$'` (install with `cargo install cargo-llvm-cov` and `rustup component add llvm-tools-preview`).
- **Mutation tests.** On a pull request, [cargo-mutants](https://mutants.rs) changes each line you touched (flips a comparison, returns a default) and fails if no test notices. Check locally with `git diff origin/main -- crates > pr.diff && cargo mutants --workspace --in-diff pr.diff`. A full run of the workspace happens weekly. Exclusions in `.cargo/mutants.toml` need a written reason.
- **Dependencies.** The `dependencies` job runs `cargo deny check` against `deny.toml`: permissive licences only, crates.io only, no known security advisories. Changing `deny.toml` is a policy change; explain it in the pull request.

Commit the workspace lockfile when dependencies change. Put public design explanations in `docs/` and link them from the README when they affect contributors.

## Roadmap status

`status/roadmap.json` drives the project status on the website. A pull request that changes the framework (`crates/`, `Cargo.toml`, `Cargo.lock` and the other paths in `AGENTS.md`) must update it in the same pull request: the work package's status and note, any gate that now has evidence, a changelog entry and the `updated` date. Check it with:

```sh
node tools/check-roadmap.mjs --diff origin/main
```

CI runs the same check. See `AGENTS.md` for the full rules, which apply to people and coding agents alike.

# ADR-0009: One unsafe item for Android's entry point

- **Status:** Accepted (by the project owner, 2026-12-15)
- **Date:** 2026-12-15
- **Owner:** project owner
- **Work packages:** B02, B08
- **PRD:** §4 (ADR-009), §12

## Context

The workspace sets `unsafe_code = "forbid"`, and AGENTS.md allows `unsafe` only where an accepted decision record names the module. Android starts a NativeActivity app by looking up the C symbol `android_main` in the app's library. Exporting a function under an unmangled name needs `#[unsafe(no_mangle)]`, which Rust 2024 counts as unsafe code. There is no way to start Rust on Android without it. iOS and macOS need no exception: winit starts them from safe code.

## Options

1. **Allow exactly one item.** The Android host crate opts out of the workspace lints, sets `unsafe_code = "deny"` and allows unsafe code on `android_main` alone.
2. **Use a macro crate that hides the attribute.** It's the same unsafe code, only harder to see and to audit.
3. **Skip Android.** Then there's no MVP, since the PRD requires Android.

## Decision

Option 1. In `platform/android-spike/src/lib.rs`, the function `android_main` may carry `#[allow(unsafe_code)]` and `#[unsafe(no_mangle)]`. Nothing else in the workspace may use unsafe code. The function body does nothing unsafe.

`tools/check-layers.mjs` enforces this. Every workspace crate must use `[lints] workspace = true`, except the crates listed under `unsafe_exceptions` in `tools/layers.json`. Each listed crate must set `unsafe_code = "deny"` and contain no more `#[allow(unsafe_code)]` lines than its listed limit (1 here).

## Evidence

The B02 host runs on the Pixel 9 emulator (Android 15), see `benches/spikes/renderer/`. A real-phone run is still needed for B02's gates, but not for this decision.

## Consequences

When B08 replaces the spike with the real Android host, the exception moves to that crate's entry module. That needs an edit to `unsafe_exceptions`, which a reviewer will see. Any further unsafe code needs a new ADR.

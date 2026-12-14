# ADR-0001: Rust toolchain and edition

- **Status:** Proposed
- **Date:** 2026-12-14
- **Owner:** project owner (to accept)
- **Work packages:** B00
- **PRD:** §4 (ADR-001), §12

## Context

Contributors, coding agents and CI need to build with the same compiler, or formatting, lints and lock resolution drift. The PRD asks for the 2024 edition with an explicit minimum supported Rust version (MSRV) set after the dependency spike.

## Options

1. Track the latest stable release. Least maintenance, but builds change under people without a commit.
2. Pin one exact toolchain in the repository and CI, and move it on purpose.
3. Declare an MSRV only, and let each machine use any newer compiler.

## Decision

Pin Rust **1.92.0** with rustfmt and clippy in `rust-toolchain.toml` and CI, using the 2024 edition across the workspace. Moving the pin is a normal pull request that runs all checks. A published MSRV (`rust-version`) is decided after the B02 spike, when the renderer and platform dependencies are known.

## Evidence

CI already runs on 1.92.0. No MSRV testing exists yet.

## Consequences

Everyone builds with the same compiler, and toolchain changes show up in review. Contributors need rustup, which installs the pinned toolchain automatically. Revisit when a chosen dependency needs a newer compiler, or before the first public release when an MSRV policy is required.

# Contributing to Tessryn

For a bug report, include the target platform, Rust version, reproduction steps, and expected and observed behavior. Discuss changes to public APIs or dependency boundaries in an issue before implementing them.

Keep pull requests focused. Explain the behavior change, include regression coverage where applicable, and list the checks you ran. For platform-specific changes, identify the device or simulator used.

## Local checks

Run these from the repository root using Rust 1.92.0, the version used in CI.

```sh
cargo +1.92.0 fmt --all -- --check
cargo +1.92.0 clippy --workspace --all-targets --locked -- -D warnings
cargo +1.92.0 test --workspace --locked
cargo +1.92.0 doc --workspace --no-deps --locked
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

Commit the workspace lockfile when dependencies change. Put public design explanations in `docs/` and link them from the README when they affect contributors.

## Roadmap status

`status/roadmap.json` drives the project status on the website. A pull request that changes the framework (`crates/`, `Cargo.toml`, `Cargo.lock` and the other paths in `AGENTS.md`) must update it in the same pull request: the work package's status and note, any gate that now has evidence, a changelog entry and the `updated` date. Check it with:

```sh
node tools/check-roadmap.mjs --diff origin/main
```

CI runs the same check. See `AGENTS.md` for the full rules, which apply to people and coding agents alike.

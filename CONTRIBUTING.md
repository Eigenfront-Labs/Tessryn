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

Commit the workspace lockfile when dependencies change. Put public design explanations in `docs/` and link them from the README when they affect contributors.

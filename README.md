# Tessryn

![Tessryn bird](assets/tessryn-bird.png)

Tessryn — an agent-native, Rust-powered, cross-platform application framework designed for predictable development, native performance and automated verification.

The initial focus is native Android and iOS applications that share Rust UI and application logic. The intended development tools let developers and coding agents discover supported components, inspect a running interface, and verify changes against repeatable tests.

## Project status

This repository contains the initial Cargo workspace. The core crate establishes a platform-independent boundary. The runtime, mobile hosts, and developer tools are planned.

## Getting started

Install Rust 1.100.1 with Rustfmt and Clippy, then check the workspace from the repository root.

```sh
rustup toolchain install 1.100.1 --profile minimal --component rustfmt --component clippy
cargo +1.100.1 test --workspace --locked
```

See the [architecture guide](docs/architecture.md) for dependency boundaries and the [contribution guide](CONTRIBUTING.md) for local checks.

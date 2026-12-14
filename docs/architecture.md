# Architecture

The Cargo workspace has two members. `crates/tessryn-core` has no dependencies or public API yet. `crates/tessryn-contracts` holds the versioned JSON formats for the development tools (see `schemas/README.md`). The following boundaries guide implementation as features land.

| Area | Responsibility | Dependency boundary |
| --- | --- | --- |
| Core | Own UI state, component identity and scheduling on one UI thread. | Use platform-neutral Rust types. Keep OS SDKs, GPU handles and development tools outside this crate. |
| Layout and scene | Compute geometry and produce an immutable description of each frame. | Express drawing operations in backend-independent types. |
| Renderer | Consume scene snapshots and manage graphics resources. | Rendering cannot call back into application composition. |
| Platform hosts | Connect input, lifecycle, accessibility and presentation to the runtime. | Hosts select concrete services and own the native integration. |
| Developer tools | Discover APIs, inspect opt-in debug sessions and verify behavior. | Tools can consume shared contracts. Release applications must run independently of the tools. |

For example, a tap enters through the host. The runtime updates the affected state, layout runs if geometry changed, and the renderer consumes the committed scene. A headless test should exercise the same event and state transitions with controlled platform services.

Keep related modules together until a dependency boundary warrants a separate crate. Place library code in each member’s `src/`, integration tests in `tests/`, runnable examples in `examples/`, and benchmarks in `benches/`. Keep the workspace lockfile at the root.

## Dependency rules in CI

`tools/check-layers.mjs` enforces the boundaries above from `cargo metadata`, using the rules in `tools/layers.json`:

- Every workspace crate must be listed there with a layer, a plane and a `pure` flag, so a new crate gets a deliberate place.
- A crate may depend only on workspace crates in a lower layer.
- Execution-plane crates ship inside apps and may not depend on development-plane crates. Tests can still use them as dev-dependencies.
- Pure crates may not depend on OS SDK or GPU crates such as `wgpu`, `winit`, `jni` or `objc2`.

Planned layers, lowest first: types (0), reactivity (1), core (2), layout and text (3), scene and semantics (4), render contract (5), renderer adapters and widgets (6), platform hosts (7) and the public SDK facade (8). Development-plane crates sit alongside: `tessryn-contracts` at 0, and the registry, inspector, verifier and CLI above the crates they read. Add each crate's entry when the crate is created.

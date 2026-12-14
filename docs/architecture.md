# Architecture

The Cargo workspace currently contains one member, `crates/tessryn-core`. It has no dependencies or public API. The following boundaries guide implementation as features land.

| Area | Responsibility | Dependency boundary |
| --- | --- | --- |
| Core | Own UI state, component identity and scheduling on one UI thread. | Use platform-neutral Rust types. Keep OS SDKs, GPU handles and development tools outside this crate. |
| Layout and scene | Compute geometry and produce an immutable description of each frame. | Express drawing operations in backend-independent types. |
| Renderer | Consume scene snapshots and manage graphics resources. | Rendering cannot call back into application composition. |
| Platform hosts | Connect input, lifecycle, accessibility and presentation to the runtime. | Hosts select concrete services and own the native integration. |
| Developer tools | Discover APIs, inspect opt-in debug sessions and verify behavior. | Tools can consume shared contracts. Release applications must run independently of the tools. |

For example, a tap enters through the host. The runtime updates the affected state, layout runs if geometry changed, and the renderer consumes the committed scene. A headless test should exercise the same event and state transitions with controlled platform services.

Keep related modules together until a dependency boundary warrants a separate crate. Place library code in each member’s `src/`, integration tests in `tests/`, runnable examples in `examples/`, and benchmarks in `benches/`. Keep the workspace lockfile at the root.

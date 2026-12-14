# Architecture

The Cargo workspace has four members:

- `crates/tessryn-types` (layer 0): generation-checked IDs (`Arena`, `NodeId`) and keyed child reconciliation.
- `crates/tessryn-reactivity` (layer 1): a single-threaded runtime with owner scopes, signals, lazy equality-aware memos, effects, watchers and batched transactions. Stale handles return errors, disposing a scope removes its subscriptions and runs its cleanups, and a randomized test checks incremental updates against full recomputation.
- `crates/tessryn-layout` (layer 1): validated `Constraints`, a `LayoutSpec` of kind (box, row, column, spacer, text, scroll, lazy column) plus ordered modifiers, and a retained `LayoutTree` that measures only changed paths, reports which nodes moved, and hit-tests through each node's transform and clip. Layout mistakes become diagnostics with stable codes. Text goes through the `TextMeasurer` interface; `FixedAdvance` stands in until the text service (B09).
- `crates/tessryn-semantics` (layer 1): roles, actions, the `SemanticTree` that tests and screen-reader adapters read, and checks for missing labels, small touch targets and repeated test IDs.
- `crates/tessryn-scene` (layer 1): the versioned, immutable `Scene`: groups with a transform, clip and opacity, and draws (rounded rectangles with solid or gradient fills, outlines, images by generation-checked `ImageId`). `Scene::damage` compares two scenes exactly and falls back to a full redraw when it can't bound a change. `ReferenceRenderer` is the CPU renderer that defines the expected pixels for GPU backends; it refuses scenes that name removed images. No GPU or OS types.
- `crates/tessryn-core` (layer 2): the `Composer`, an explicit `ComposeCx` API (no macros) with keyed children, `remember`, node-owned effects and thread-safe message senders, and a frame scheduler with per-phase dirty flags (compose, layout, paint, semantics) and a virtual clock. A paint-only change repaints without composing or laying out, an idle screen requests no frames, and a randomized test checks incremental frames against a full rebuild. It runs layout through `tessryn-layout`, builds the semantic tree with layout bounds, hit-tests for actionable nodes and virtualizes lists with `lazy_column`, which mounts only the rows in view plus overscan. Paint functions get the node's size and return a `Drawing`; every frame that changes something visible commits an immutable scene and reports its damage. Recomposing a node still reruns its whole subtree; skipping unchanged children comes later.
- `crates/tessryn-core::component`: the `component!` macro, which declares a widget's props struct, constructor, setters and typed descriptor from one declaration, so the registry can't drift from the compiled API.
- `crates/tessryn-contracts` (development plane): the versioned JSON formats for the development tools (see `schemas/README.md`), including the component registry and an adapter that turns `cargo --message-format=json` output into diagnostics with source locations.
- `crates/tessryn-registry` (development plane): converts compiled descriptors into the registry contract, collects every crate's `DIAGNOSTICS` list, and generates `docs/diagnostics.md`. Its `tessryn-registry` tool prints either as a JSON envelope. Tests fail if a crate emits an undocumented code or the generated doc is stale.
- `crates/tessryn-inspector` (development plane): read-only, paged snapshots of a running UI's last frame (tree, bounds, semantics, dirty flags and phase counters) and semantic selectors (test ID, role and label, node ID). Field values and keys need an explicit capability, nodes marked sensitive always show `[redacted]`, and stale cursors and node IDs are refused. It has no transport yet; a local, authenticated one comes with the CLI.
- `crates/tessryn-core` input: `Composer::dispatch` is the one input path for hosts and tests. A tap is hit-tested to the top-most enabled control and becomes Activate or Toggle; screen-reader and keyboard actions go straight to a node. Handlers registered with `on_action` run as one transaction, and their writes apply in the next frame. `tessryn_core::services` holds the storage and seeded-randomness interfaces apps receive instead of reaching for the OS.
- `crates/tessryn-test` (development plane): a headless harness on a virtual clock that sends taps, actions and text through `dispatch`, finds nodes by semantic selectors, settles the UI, and gives text snapshots of the semantic tree and scene. Headless tests can't show native text input, screen-reader behaviour, real fonts or GPU output; those need devices. The following boundaries guide implementation as features land.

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

Layers, lowest first: types (0); reactivity, layout, scene and semantics (1), which are pure and independent of each other; core (2), which connects them. Planned above core: text (3), render contract (4), renderer adapters and widgets (5), platform hosts (6) and the public SDK facade (7). Development-plane crates sit alongside: `tessryn-contracts` at 1 (it reads the shared diagnostic types), `tessryn-inspector` at 3, `tessryn-test` at 4, `tessryn-registry` at 5 (it collects every crate's codes), and the planned verifier and CLI above the crates they read. Each crate documents the diagnostic codes it emits in a `DIAGNOSTICS` constant. Add each crate's entry when the crate is created.

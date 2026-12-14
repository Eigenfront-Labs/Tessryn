# ADR-0005: Renderer selection by device spike

- **Status:** Proposed. The decision itself waits on B02 evidence.
- **Date:** 2026-12-14
- **Owner:** project owner (to accept)
- **Work packages:** B02, B07
- **PRD:** §4 (ADR-005), §8.2

## Context

The renderer has to draw on capable Android phones (Vulkan) and iPhones (Metal) with good frame pacing, bounded memory and correct text and images. Choosing it from documentation alone risks finding late that a backend is slow, unsupported or incorrect on real phones.

## Options

1. wgpu with Vello's hybrid (CPU and GPU) renderer.
2. wgpu with Vello's compute renderer.
3. wgpu with a narrowly scoped raster fast path owned by Tessryn.
4. A Skia binding, only if the options above fail on correctness or device support.

A CPU reference backend is built in every case (B06), for headless tests and golden scenes.

## Risks

### Vello maturity (options 1 and 2)

Vello is pre-1.0 and its API, output and device support may still change between releases. The compute renderer depends on GPU compute features that many Android drivers handle poorly, which is why the hybrid renderer is scored as a separate option. Being a candidate is not a commitment: a Vello option can only win if the spike shows all of the following on the test devices.

- **Pinned version.** The spike records the exact Vello and wgpu versions and the upstream known issues that apply to them. A later upgrade is treated as a change that has to pass the same checks again.
- **Device coverage.** It draws on the Android phone (Vulkan) and the iPhone (Metal) without a silent fall back to software rendering.
- **Lifecycle.** It survives surface recreation, backgrounding, resize and device loss, or reports a clear error.
- **Correctness.** Its output matches the CPU reference backend within a documented tolerance on the golden scenes, text and images included.
- **Bounded resources.** Memory and resource use stay within set limits during a sustained scroll.
- **Maintenance.** The build works on all three hosts, the licence is compatible, and any upstream bug that blocks the MVP has a workaround or a fix we can carry.

If a Vello option misses any of these, it is not chosen, even if it scores well elsewhere. The choice falls to option 3, or to option 4 when option 3 also fails on correctness or device support.

## Decision

Not made yet. Run the B02 spike on at least one capable Android arm64 phone and one iPhone, plus the macOS host, and score each option with the PRD §8.2 matrix:

| Criterion | Weight |
|---|---|
| Device coverage | 25% |
| Frame time p95 and p99 | 25% |
| Memory and energy | 20% |
| Correctness, text and image support | 15% |
| Maintainability, licence and build | 15% |

The spike must also cover surface recreation, backgrounding, resize and device loss. Record raw data, device models and OS versions in `benches/spikes/renderer/`, then fill in this ADR's Decision and Evidence sections.

## Evidence

**Not yet decision evidence:** these are emulator, simulator and desktop runs. Gates M1 and M4 need a real Android phone and a real iPhone. Only the wgpu with own raster path (option 3) has been built so far. No Vello option has run yet.

The 2026-12-15 runs of `crates/tessryn-spike` are in `benches/spikes/renderer/`. Each run draws a 64×64 golden scene through wgpu and compares it with the CPU reference backend, within a tolerance of 2/255. Then it draws continuously while the platform suspends, resumes, resizes and rotates it.

| Run | Adapter | Lifecycle | Golden scene |
|---|---|---|---|
| macOS 27.2.1, Apple M4 | Metal | resize | match (max diff 0.0018) |
| iPhone 16 Pro simulator, iOS 18.6 | Metal (simulator) | background, resume, rotation | match |
| Pixel 9 emulator, Android 15 | Vulkan on llvmpipe (software) | background, resume, rotation | match |

The frame times in these files are vsync-bound simulator and emulator numbers. They aren't performance results.

**wgpu version.** The spike pins wgpu 30.0.2. wgpu 31.0.1's Metal backend probes for indirect command buffers at startup and aborts on the iOS simulator ("not supported in the simulator"). Turning on `STRICT_WEBGPU_COMPLIANCE` skips the probe, but then the simulator's adapter is rejected. The fix is merged upstream in gfx-rs/wgpu#11209, with a 31.x backport open in gfx-rs/wgpu#11365. Move to wgpu 31 once a 31.0.x release includes it, and re-run `platform/ios-spike/run.sh` to confirm.

## Consequences

Renderer types stay private to adapter crates, so the choice can change without touching the scene IR or public API. If no option is reliable on a phone by the end of Stage 1 (MVP plan, week 6), narrow the device matrix or take the simpler raster path, and record why in a new ADR.

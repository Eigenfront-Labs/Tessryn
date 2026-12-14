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

None yet. No device spike has run.

## Consequences

Renderer types stay private to adapter crates, so the choice can change without touching the scene IR or public API. If no option is reliable on a phone by the end of Stage 1 (MVP plan, week 6), narrow the device matrix or take the simpler raster path, and record why in a new ADR.

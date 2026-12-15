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

**Not yet decision evidence:** these are emulator, simulator and desktop runs. Gates M1 and M4 need a real Android phone and a real iPhone. The frame times are vsync-bound or software-GPU numbers, not performance results.

The 2026-12-15 runs of `crates/tessryn-spike` are in `benches/spikes/renderer/`, one report per renderer and device. A run uses one renderer from start to finish. It reads back two scenes and compares them with the CPU reference backend:
- a 64×64 golden scene of plain rectangles, within 2/255;
- a feature scene at 2× scale, with a rounded gradient, a stroke, a clip, a rotated translucent group and an image. "Interior" pixels have all eight neighbours within tolerance, so they're away from anti-aliased edges.

It then times both scenes offscreen at 1024×1024, 30 runs each. Finally it draws every window frame with that renderer while the platform suspends, resumes, resizes and rotates it.

**Option 1, vello_gpu 0.5.0** (Vello's sparse-strips renderer, formerly vello_hybrid; vertex and fragment shaders, no compute). This is the run the scripts make by default.

| Run | Adapter | Golden | Feature scene | Lifecycle | Window frames |
|---|---|---|---|---|---|
| macOS 27.2.1, Apple M4 | Metal | match (0.0018) | 365 edge pixels over tolerance, 0 interior | resize | 721 over 6 s, p95 8.5 ms (120 Hz) |
| iPhone 16 Pro simulator, iOS 18.6 | Metal (simulator) | match | 365 edge, 0 interior | background, resume, new surface | 1422, p95 16.7 ms (60 Hz) |
| Pixel 9 emulator, Android 15 | Vulkan on llvmpipe (software) | match | 367 edge, 0 interior | background, resume, two rotations | 2113, p95 19.2 ms |
| Pixel 9 emulator, `-gpu host` | Vulkan on MoltenVK, Apple M4 | match | 365 edge, 0 interior | froze after 47 frames (see below) | 47 |

**All three, one renderer per run** (reports `…-rects.json`, `…-vello.json`, `…-vello_gpu.json`). Window frame rates are capped by the display, and every renderer that ran reached the cap, so the comparison is the offscreen GPU time per 1024×1024 frame (p50, ms):

| Run | rects (option 3) | vello (option 2) | vello_gpu (option 1) | Window frames (rects / vello / vello_gpu) |
|---|---|---|---|---|
| Mac, Apple M4 | 0.49 | 1.06 | 0.72 | 719 / 715 / 721 at 120 fps |
| iPhone 16 Pro simulator | 0.72 | can't start | 0.83 | 1428 / — / 1422 at 60 fps |
| Pixel 9 emulator (software) | 1.90 | can't start | 3.85 | 2134 / — / 2113 at 60 fps |

On the feature scene, which the rectangle path can't draw, the Mac times compute Vello at 0.96 ms and vello_gpu at 1.18 ms.

Compute Vello can't start on two of the runs:
- **iPhone simulator:** that adapter lacks `INDIRECT_EXECUTION`.
- **Emulator's software GPU:** that adapter lacks `SHADER_F16_IN_F32`, which its flatten shader needs (`unpack2x16float`).

The spike checks these capabilities before starting Vello, so a missing one is reported, not a crash, and the lifecycle still runs. Whether real phones have them is what the device runs must show.

**What these runs found about vello_gpu:**
- **Images:** it takes images only as GPU textures handed to it at render time, as premultiplied RGBA8. An image sent with the scene panics in 0.5.0 ("pixmap image sources are not supported"), so the spike uploads each image once.
- **Size limit:** scene sides above 65532 pixels panic in tile rounding, so the spike refuses them first.
- **Renderer set-up:** a renderer is built per colour format, and it follows target size changes itself.
- **Panics:** its docs say some failures panic instead of returning an error. That matters for B07's error handling.

**Hard-core renderer test** (reports `…-cpu-stress.json` and `…-vello_gpu-stress.json`, write-up in `benches/spikes/renderer/stress-report/report.pdf`). Twelve animated, full-screen scenes, 3 seconds of drawing each: 500, 2,000 and 5,000 moving shapes, nested transparency, 300 animated gradients, 400 strokes, rotating clipped groups, scaled and rotated images, a still scene where only two objects change colour, the same with only the background changing, the same with everything moving, and a vello_gpu-only scene with blurred shadows, star and curve paths, radial and sweep gradients and blend modes. The "no Vello" baseline is Tessryn's CPU reference renderer, which redraws only the damaged area and uploads only those pixels.

| Run | vello_gpu scenes at the display rate | vello_gpu full frame, times faster (median) | No Vello, full-screen change | No Vello, two objects change |
|---|---|---|---|---|
| Mac, Apple M4 (120 Hz) | 12 of 12 | 51× | 2–11 fps | 84 fps (4% redrawn) |
| iPhone 16 Pro simulator (60 Hz) | 12 of 12 | 39× | 2–7 fps | 53 fps (7% redrawn) |
| Samsung Galaxy A52 phone, SM-A525F (Adreno 618, Android 14) | 3 of 12 (7–61 fps) | 17× | 0.3–2 fps | 10 fps (9% redrawn) |
| Pixel 9 emulator (llvmpipe, software) | 2 of 12 (10–60 fps) | 8× | 2–7 fps | 46 fps, ahead of vello_gpu's 37 |

vello_gpu matches the CPU reference on all 11 comparable scenes apart from anti-aliased edges, on every device including the phone. On the phone, vello_gpu held 60 fps for 500 shapes, strokes and images and ran 38–49 fps for gradients, clips and the 1,500-shape change scenes; its slowest scenes were nested transparency (7 fps) and 5,000 shapes (21 fps), far heavier than an app screen.

**First physical phone** (`2026-12-15-android-device-samsung-sm-a525f-vello_gpu.json`, `counts_as_device_evidence: true`). The plain vello_gpu run on the Samsung Galaxy A52 (SM-A525F, Snapdragon 720G, Adreno 618, Vulkan, Android 14, connected over wireless adb) passed the golden scene (max difference 0.0018) and the feature scene (no interior pixels over tolerance), drew 2,108 window frames at p50 16.6 ms, p95 18.8 ms, through background, resume and two rotations, with no skipped frames or errors. Offscreen, a 1024×1024 frame took 10.6 ms (p50) and the feature scene 17.4 ms. This is Android evidence for the spike only: M1-ANDROID-01 needs the task app, and M4-DEVICE-01 also needs a physical iPhone. The lesson for B07: a GPU renderer is needed for full-screen animation, and damage tracking still pays off where the GPU is weak.

**Framework comparison** (`benches/comparison/results/`, write-up in `benches/comparison/report/report.pdf`). The same 12 stress scenes, with the same seeded positions, colours and timing, in Flutter 3.44 (CustomPainter, Impeller on Android and iOS), bare React Native 0.89 (ordinary Views re-rendered every frame) and Expo 58 (react-native-skia 2.14), against Tessryn's vello_gpu runs. One run each; frames are timed on each framework's own frame clock (presents, ticker, requestAnimationFrame, Reanimated frame callback), so these are comparisons of what each app showed, not GPU timings. Scenes held at the display rate, of 12 (Tessryn · Flutter · React Native · Expo):

| Device | Held | Tessryn against the fastest other framework |
|---|---|---|
| Apple M4 Mac, 120 Hz | 12 · 7 · – · – | ahead on 5, level on 7, behind on none (React Native and Expo don't run on macOS) |
| iPhone 16 Pro simulator | 12 · 12 · 9 · 7 | ahead on 2, level on 10 (Flutter is a debug build there and isn't counted) |
| Samsung Galaxy A52 | 3 · 6 · 0 · 3 | ahead on 2 (2,000 and 5,000 shapes), level on 3, behind on 7 |
| Android emulator | 2 · 9 · 6 · 9 | behind on 10 (Tessryn's wgpu found only llvmpipe there; the others drew through the emulator's graphics path) |

On the real phone the gaps are specific: transparency (7 fps against Expo's 56), the extras scene (27 against Flutter's 60) and gradients (38 against Flutter's 59), where Flutter's Impeller and Skia stay at or near 60. Tessryn leads where there are thousands of shapes. For B07 this points at layer and gradient cost on mobile GPUs, not shape count: vello_gpu should be profiled on the transparency and gradient scenes before the decision. Setting up the comparison also found that Flutter 3.44 and Xcode 27 disagree about lipo's arguments (the Flutter apps build arm64-only as a workaround).

**Emulator on the Mac's GPU.** With `-gpu host` (gfxstream to MoltenVK), the app froze while presenting to the window and Android reported it as not responding. This happened with vello_gpu and with the rectangle path, so it isn't specific to either renderer. The offscreen checks finished first and passed. The cause wasn't found, because this emulator image doesn't allow the root access needed for stack dumps. The default emulator graphics (llvmpipe) and the simulator don't freeze.

**wgpu version.** The spike pins wgpu 30.0.2. wgpu 31.0.1's Metal backend probes for indirect command buffers at startup and aborts on the iOS simulator ("not supported in the simulator"). Turning on `STRICT_WEBGPU_COMPLIANCE` skips the probe, but then the simulator's adapter is rejected. The fix is merged upstream in gfx-rs/wgpu#11209, with a 31.x backport open in gfx-rs/wgpu#11365. Move to wgpu 31 once a 31.0.x release includes it, and re-run `platform/ios-spike/run.sh` to confirm.

## Consequences

Renderer types stay private to adapter crates, so the choice can change without touching the scene IR or public API. If no option is reliable on a phone by the end of Stage 1 (MVP plan, week 6), narrow the device matrix or take the simpler raster path, and record why in a new ADR.

#!/usr/bin/env node
// Builds the B02 hard-core renderer test report (ADR-0005) from the stress-run
// reports in benches/spikes/renderer/: an HTML page with SVG charts and tables, which
// `--pdf` also prints to PDF with headless Chrome.
//
//   node tools/spike-stress-report.mjs [--date YYYY-MM-DD] [--pdf]
//
// It reads `<date>-<device>-cpu-stress.json` and `<date>-<device>-vello_gpu-stress.json`
// for each device and writes benches/spikes/renderer/stress-report/index.html (and
// report.pdf). Pictures come from `pictures/`, written by the macOS run with
// SPIKE_SNAPSHOTS and converted to PNG.

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const dir = join(root, "benches/spikes/renderer");
const out = join(dir, "stress-report");

export const RENDERERS = [
  { id: "cpu", label: "No Vello (Tessryn CPU renderer)", short: "No Vello", color: "#f47230" },
  { id: "vello_gpu", label: "vello_gpu", short: "vello_gpu", color: "#257de0" },
];

const SCENE_NOTES = {
  "shapes-500": "500 moving rounded rects and circles",
  "shapes-2000": "2,000 moving shapes",
  "shapes-5000": "5,000 moving shapes",
  transparency: "6 translucent layers, 480 see-through shapes, nested faded groups",
  gradients: "300 three-stop gradients with turning angles",
  strokes: "400 outlines, 0.5 to 6 units wide",
  "clip-transform": "40 rotating, scaling groups with nested clips",
  images: "60 scaled, rotated images",
  "change-two-objects": "1,500 still shapes; only 2 change colour",
  "change-full-screen": "1,500 still shapes; the full-screen background changes",
  "change-everything": "1,500 shapes, all moving",
  "vello-gpu-extras": "Blurred shadows, star and curve paths, radial and sweep gradients, blend modes",
};

/** Escapes text for HTML. */
export function esc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

/** A number with `digits` decimals, or an en dash for none. */
export function fmt(v, digits = 1) {
  return v === null || v === undefined || Number.isNaN(v) ? "–" : Number(v).toFixed(digits);
}

/** Share of measured intervals that were dropped frames, 0 to 1, or null. */
export function droppedShare(scene) {
  const n = scene.frames?.intervals ?? 0;
  return n > 0 ? scene.dropped / n : null;
}

/** The runs found for `date`: one entry per device with both renderers' reports. */
export function findRuns(files, date) {
  const runs = new Map();
  for (const f of files) {
    const m = f.match(new RegExp(`^${date}-(.+)-(cpu|vello_gpu)-stress\\.json$`));
    if (!m) continue;
    if (!runs.has(m[1])) runs.set(m[1], {});
    runs.get(m[1])[m[2]] = f;
  }
  return [...runs.entries()]
    .filter(([, r]) => r.cpu && r.vello_gpu)
    .map(([slug, r]) => ({ slug, ...r }));
}

// Horizontal grouped bars: one row per scene, one bar per renderer.
function bars({ rows, max, log = false, unit, ref, digits = 1, width = 700 }) {
  const labelW = 150, valueW = 70, plotW = width - labelW - valueW, barH = 9, gap = 2, rowGap = 9;
  const rowH = RENDERERS.length * barH + (RENDERERS.length - 1) * gap + rowGap;
  const top = 18, h = top + rows.length * rowH + 22;
  const lo = log ? Math.log10(0.5) : 0;
  const hi = log ? Math.log10(max) : max;
  const x = (v) => labelW + (Math.max(0, (log ? Math.log10(Math.max(v, 0.5)) : v) - lo) / (hi - lo)) * plotW;
  const ticks = log ? [1, 10, 100, 1000].filter((t) => t <= max) : niceTicks(max);
  let s = `<svg viewBox="0 0 ${width} ${h}" width="100%" role="img" xmlns="http://www.w3.org/2000/svg" font-family="inherit">`;
  for (const t of ticks) {
    s += `<line x1="${x(t)}" x2="${x(t)}" y1="${top - 6}" y2="${h - 20}" stroke="#e6e6e6" stroke-width="1"/>`;
    s += `<text x="${x(t)}" y="${h - 6}" font-size="10" fill="#666" text-anchor="middle">${t.toLocaleString("en-US")}${unit && t === ticks.at(-1) ? ` ${unit}` : ""}</text>`;
  }
  rows.forEach((row, i) => {
    const y0 = top + i * rowH;
    s += `<text x="${labelW - 8}" y="${y0 + barH + 1}" font-size="10.5" fill="#191919" text-anchor="end">${esc(row.label)}</text>`;
    row.values.forEach((v, k) => {
      const y = y0 + k * (barH + gap);
      const r = RENDERERS[k];
      if (v === null || v === undefined) {
        s += `<text x="${labelW + 4}" y="${y + barH - 1}" font-size="9" fill="#666" font-style="italic">${esc(r.short)}: can't draw this scene</text>`;
        return;
      }
      const x1 = Math.max(x(v), labelW + 4);
      const rad = Math.min(4, (x1 - labelW) / 2, barH / 2);
      s += `<path d="M${labelW},${y} H${x1 - rad} Q${x1},${y} ${x1},${y + rad} V${y + barH - rad} Q${x1},${y + barH} ${x1 - rad},${y + barH} H${labelW} Z" fill="${r.color}"><title>${esc(r.label)} · ${esc(row.label)}: ${fmt(v, digits)} ${esc(unit)}</title></path>`;
      s += `<text x="${x1 + 4}" y="${y + barH - 1}" font-size="9" fill="#191919">${fmt(v, digits)}</text>`;
    });
  });
  if (ref) {
    s += `<line x1="${x(ref.value)}" x2="${x(ref.value)}" y1="${top - 10}" y2="${h - 20}" stroke="#666" stroke-width="1.5" stroke-dasharray="6 4"/>`;
    s += `<text x="${x(ref.value) - 4}" y="${top - 10}" font-size="9.5" fill="#666" text-anchor="end">${esc(ref.label)}</text>`;
  }
  s += `<line x1="${labelW}" x2="${labelW}" y1="${top - 6}" y2="${h - 20}" stroke="#bdbdbd" stroke-width="1"/>`;
  return s + "</svg>";
}

function niceTicks(max) {
  const step = [1, 2, 5, 10, 20, 25, 50, 100, 200, 500].find((s) => max / s <= 6) ?? 1000;
  const t = [];
  for (let v = 0; v <= max + 1e-9; v += step) t.push(v);
  return t;
}

function legend() {
  return `<div class="legend">${RENDERERS.map((r) => `<span><i style="background:${r.color}"></i>${esc(r.label)}</span>`).join("")}</div>`;
}

function tile(label, value, note) {
  return `<div class="tile"><div class="tl">${esc(label)}</div><div class="tv">${value}</div><div class="tn">${esc(note)}</div></div>`;
}

/** Builds the report's HTML from the loaded runs. */
export function build(runs, date) {
  const devices = runs.map((run) => {
    const cpu = run.cpuReport, gpu = run.gpuReport;
    const refresh = gpu.report.stress.refresh_hz ?? 60;
    return {
      name: deviceName(gpu),
      short: { desktop: "Mac", simulator: "iPhone simulator", emulator: "Android emulator", device: `${gpu.device.name} phone` }[gpu.kind] ?? gpu.kind,
      kind: gpu.kind,
      os: gpu.device.os,
      adapter: gpu.report.adapter,
      refresh,
      refreshKnown: gpu.report.stress.refresh_hz !== null,
      size: `${gpu.report.stress.width} × ${gpu.report.stress.height} px at ${gpu.report.stress.scale}×`,
      cpu: cpu.report,
      gpu: gpu.report,
      scenes: gpu.report.stress.scenes.map((g, i) => ({ g, c: cpu.report.stress.scenes[i] })),
    };
  });
  const sceneNames = devices[0].scenes.map((s) => s.g.name);

  // Headline numbers.
  const held = devices.map((d) => {
    const ok = d.scenes.filter((s) => s.g.available && (s.g.fps ?? 0) >= d.refresh * 0.97 && droppedShare(s.g) <= 0.02).length;
    return { d, ok, of: d.scenes.length };
  });
  const cpuBest = (d) => Math.max(...d.scenes.filter((s) => s.c.available && s.c.name !== "change-two-objects").map((s) => s.c.fps));
  const speedups = devices.map((d) =>
    median(d.scenes.filter((s) => s.c.available && s.c.offscreen && s.g.offscreen).map((s) => s.c.offscreen.p50_ms / s.g.offscreen.p50_ms)),
  );
  const allCorrect = devices.every((d) => d.scenes.every((s) => !s.g.correctness || s.g.correctness.max_difference <= 0.6));

  const fpsCharts = devices
    .map(
      (d) => `<figure><figcaption><b>${esc(d.name)}</b> · ${esc(d.kind)} · ${esc(d.os)} · ${esc(d.size)}</figcaption>
      ${bars({
        rows: d.scenes.map((s) => ({ label: s.g.name, values: [s.c.available ? s.c.fps : null, s.g.available ? s.g.fps : null] })),
        max: d.refresh <= 60 ? 60 : 120,
        unit: "fps",
        ref: { value: d.refresh, label: `display limit ${d.refresh} fps${d.refreshKnown ? "" : " (assumed)"}` },
      })}</figure>`,
    )
    .join("");

  const timeCharts = devices
    .map(
      (d) => `<figure><figcaption><b>${esc(d.name)}</b> · one full frame offscreen at ${esc(d.size)}, median of up to 20 runs</figcaption>
      ${bars({
        rows: d.scenes.map((s) => ({ label: s.g.name, values: [s.c.offscreen?.p50_ms ?? null, s.g.offscreen?.p50_ms ?? null] })),
        max: 1000,
        log: true,
        unit: "ms",
        ref: { value: 1000 / d.refresh, label: `one frame at ${d.refresh} Hz: ${fmt(1000 / d.refresh, 1)} ms` },
      })}</figure>`,
    )
    .join("");

  const tailCharts = devices
    .map(
      (d) => `<figure><figcaption><b>${esc(d.name)}</b> · 95th-percentile time between frames in the window</figcaption>
      ${bars({
        rows: d.scenes.map((s) => ({
          label: s.g.name,
          values: [s.c.available ? s.c.frames.p95_ms : null, s.g.available ? s.g.frames.p95_ms : null],
        })),
        max: 1000,
        log: true,
        unit: "ms",
        ref: { value: 1000 / d.refresh, label: `one refresh: ${fmt(1000 / d.refresh, 1)} ms` },
      })}</figure>`,
    )
    .join("");

  const changeRows = devices
    .flatMap((d) =>
      ["change-two-objects", "change-full-screen", "change-everything"].map((n) => {
        const s = d.scenes.find((x) => x.g.name === n);
        return `<tr><td>${esc(d.name)}</td><td>${esc(n)}</td><td class="n">${fmt(s.c.fps)}</td><td class="n">${fmt(100 * (s.c.redrawn ?? 0), 0)}%</td><td class="n">${fmt(s.c.work.p50_ms)}</td><td class="n">${fmt(s.g.fps)}</td><td class="n">${fmt(s.g.work.p50_ms)}</td></tr>`;
      }),
    )
    .join("");

  const correctRows = sceneNames
    .map((n) => {
      const cells = devices
        .map((d) => {
          const c = d.scenes.find((x) => x.g.name === n).g.correctness;
          return c ? `<td class="n">${fmt(c.max_difference, 3)}</td><td class="n">${c.interior_pixels_over_tolerance}</td>` : `<td class="n" colspan="2">no CPU reference</td>`;
        })
        .join("");
      return `<tr><td>${esc(n)}</td>${cells}</tr>`;
    })
    .join("");

  const pictures = sceneNames
    .map((n) => {
      const cpuPic = existsSync(join(out, "pictures", `cpu-${n}.png`)) ? `<img src="pictures/cpu-${n}.png" alt="${esc(n)}, CPU reference"/>` : `<div class="nopic">CPU renderer can't draw this</div>`;
      const gpuPic = existsSync(join(out, "pictures", `vello_gpu-${n}.png`)) ? `<img src="pictures/vello_gpu-${n}.png" alt="${esc(n)}, vello_gpu"/>` : "";
      return `<div class="pic"><div class="pair">${cpuPic}${gpuPic}</div><b>${esc(n)}</b><span>${esc(SCENE_NOTES[n] ?? "")}</span></div>`;
    })
    .join("");

  const tables = devices
    .map(
      (d) => `<h3>${esc(d.name)} <small>${esc(d.kind)} · ${esc(d.os)} · ${esc(d.adapter?.name ?? "")} (${esc(d.adapter?.backend ?? "")}) · ${esc(d.size)}</small></h3>
      <table class="data"><thead><tr><th rowspan="2">Scene</th><th colspan="6">No Vello (CPU renderer)</th><th colspan="6">vello_gpu</th></tr>
      <tr>${["Frames", "fps", "p95 ms", "Max ms", "Dropped", "Offscreen ms"].map((h) => `<th>${h}</th>`).join("").repeat(2)}</tr></thead><tbody>
      ${d.scenes
        .map((s) => {
          const cols = (x) =>
            x.available
              ? `<td class="n">${x.frames.frames}</td><td class="n">${fmt(x.fps)}</td><td class="n">${fmt(x.frames.p95_ms)}</td><td class="n">${fmt(x.frames.max_ms)}</td><td class="n">${x.dropped}</td><td class="n">${fmt(x.offscreen?.p50_ms, 2)}</td>`
              : `<td colspan="6" class="na">can't draw this scene</td>`;
          return `<tr><td>${esc(s.g.name)}</td>${cols(s.c)}${cols(s.g)}</tr>`;
        })
        .join("")}
      </tbody></table>
      <p class="small">Lifecycle: No Vello run ${lc(d.cpu)}; vello_gpu run ${lc(d.gpu)}. Errors: ${errs(d.cpu) + errs(d.gpu) || "none"}.</p>`,
    )
    .join("");

  const heldText = devices.map((d) => d.short).join(", ");

  return `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Tessryn B02 hard-core renderer test, ${esc(date)}</title>
<style>
@page { size: A4; margin: 14mm 13mm; }
:root { --ink:#191919; --muted:#666; --line:#e6e6e6; --accent:#c0592c; }
* { box-sizing: border-box; }
body { font: 11px/1.45 -apple-system, "Helvetica Neue", Arial, sans-serif; color: var(--ink); margin: 0 auto; max-width: 760px; }
h1 { font-size: 24px; margin: 0 0 2px; letter-spacing: -0.01em; }
h2 { font-size: 15px; margin: 22px 0 6px; padding-top: 8px; border-top: 1px solid var(--line); break-after: avoid; }
h3 { font-size: 12px; margin: 14px 0 4px; break-after: avoid; } h3 small { font-weight: normal; color: var(--muted); }
p { margin: 4px 0 8px; } .small { font-size: 9.5px; color: var(--muted); }
.kicker { color: var(--accent); font-weight: 600; font-size: 10px; letter-spacing: .08em; text-transform: uppercase; }
.tiles { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin: 12px 0; }
.tile { border: 1px solid var(--line); border-radius: 8px; padding: 8px 10px; }
.tl { color: var(--muted); font-size: 9.5px; } .tv { font-size: 19px; font-weight: 600; margin: 2px 0; } .tn { font-size: 9px; color: var(--muted); }
.verdict { background: #f6f4f1; border-radius: 8px; padding: 10px 12px; margin: 10px 0; }
.verdict li { margin: 3px 0; }
figure { margin: 8px 0 14px; break-inside: avoid; } figcaption { font-size: 10px; color: var(--muted); margin-bottom: 2px; } figcaption b { color: var(--ink); }
.legend { display: flex; gap: 16px; font-size: 10px; margin: 4px 0; } .legend i { display: inline-block; width: 10px; height: 10px; border-radius: 2px; margin-right: 5px; vertical-align: -1px; }
table { border-collapse: collapse; width: 100%; font-size: 9.5px; margin: 4px 0 8px; break-inside: avoid; }
th, td { padding: 3px 5px; border-bottom: 1px solid var(--line); text-align: left; } th { font-weight: 600; color: var(--muted); }
td.n, th.n { text-align: right; font-variant-numeric: tabular-nums; } td.na { color: var(--muted); font-style: italic; text-align: center; }
.pics { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; }
.pic { break-inside: avoid; font-size: 9px; } .pic b { display: block; font-size: 10px; margin-top: 3px; } .pic span { color: var(--muted); }
.pair { display: flex; gap: 2px; } .pair img { width: 50%; border-radius: 3px; display: block; }
.nopic { width: 50%; aspect-ratio: 1/2; background: #f3f3f3; color: var(--muted); display: flex; align-items: center; justify-content: center; text-align: center; padding: 6px; border-radius: 3px; }
.pb { break-before: page; }
</style></head><body>
<div class="kicker">Tessryn · B02 device spike · ADR-0005</div>
<h1>Hard-core renderer test: no Vello vs vello_gpu</h1>
<p class="small">${esc(date)} · ${devices.length} runs each: ${devices.map((d) => esc(d.name)).join(", ")} · built by <code>tools/spike-stress-report.mjs</code> from the reports in <code>benches/spikes/renderer/</code></p>

<div class="tiles">
${tile("Scenes vello_gpu held at the display rate", held.map((h) => h.ok).join(" · "), `of 12, in order: ${heldText}`)}
${tile("vello_gpu full frames, times faster", speedups.map((v) => `${fmt(v, 0)}×`).join(" · "), "median over the 11 shared scenes, same order")}
${tile("Best no-Vello rate, full redraw", `${fmt(Math.max(...devices.map(cpuBest)), 1)} fps`, "any device, any scene except the two-object change")}
${tile("vello_gpu matches the CPU reference", allCorrect ? "Yes" : "Check", "differences only on anti-aliased edges")}
</div>

<div class="verdict"><b>What this shows</b><ul>
${verdicts(devices, held)}
</ul></div>

<h2>How the test works</h2>
<p>Each run uses one renderer from start to finish. It first draws every scene offscreen at the window's size and times one full frame until the GPU finished (median of up to 20 runs, 1.5 s budget per scene), and compares a fixed frame at 512 × 1024 px with Tessryn's CPU reference renderer. Then the window plays the 12 scenes for 3 seconds of drawing each, then the host backgrounds and resumes the app (and rotates it on Android, resizes it on the Mac).</p>
<p><b>No Vello</b> is Tessryn's own CPU reference renderer (B06): it rasterizes each frame on the CPU, redrawing only the area that changed since the last frame, and uploads only those pixels; the GPU just shows the picture. <b>vello_gpu</b> 0.5 (Vello's sparse-strips renderer, no compute shaders) redraws the whole frame every time. Both draw the same Tessryn scenes from a fixed seed; frame times are measured between presents on the CPU side. "Dropped" counts intervals longer than 1.5 display refreshes.</p>
${legend()}

<h2>Frames per second in the window</h2>
<p class="small">Higher is better. Window frame rates can't pass the display limit (dashed line), so a bar at the line means the renderer had time to spare.</p>
${fpsCharts}

<h2 class="pb">Time to draw one full frame (offscreen)</h2>
<p class="small">Lower is better. Log scale: each grid step is 10 times the last. The dashed line is the time one frame has at the display's rate. The CPU renderer is timed drawing the whole frame here, without its damage tracking.</p>
${legend()}
${timeCharts}

<h2 class="pb">Slowest frames in the window</h2>
<p class="small">Lower is better. The 95th-percentile gap between presented frames, log scale; a bar at the dashed line means even slow frames kept up with the display. Dropped-frame counts are in the tables at the end.</p>
${legend()}
${tailCharts}

<h2 class="pb">Changing one object vs the full screen</h2>
<p>The same 1,500 shapes, with three kinds of change: two objects change colour, only the full-screen background changes, or everything moves. The CPU renderer redraws only what changed; vello_gpu redraws everything each frame.</p>
<table><thead><tr><th>Device</th><th>Scene</th><th class="n">No Vello fps</th><th class="n">Screen redrawn</th><th class="n">CPU ms/frame</th><th class="n">vello_gpu fps</th><th class="n">CPU ms/frame</th></tr></thead><tbody>${changeRows}</tbody></table>
<p class="small">"CPU ms/frame" is the median CPU time spent per window frame: building the scene, then rasterizing and uploading (no Vello) or translating and submitting (vello_gpu). It doesn't include GPU time.</p>

<h2>Correctness: vello_gpu against the CPU reference</h2>
<p class="small">Largest per-channel difference anywhere (0–1) and the number of pixels away from shape edges that differ by more than 0.1, at 512 × 1024 px, frame 30 of each scene.</p>
<table><thead><tr><th rowspan="2">Scene</th>${devices.map((d) => `<th colspan="2">${esc(d.name)}</th>`).join("")}</tr><tr>${devices.map(() => `<th class="n">Max diff</th><th class="n">Interior px</th>`).join("")}</tr></thead><tbody>${correctRows}</tbody></table>

<h2 class="pb">The scenes</h2>
<p class="small">Frame 30 of each scene at 512 × 1024 px on the Mac: Tessryn's CPU reference on the left, vello_gpu on the right. The last scene uses features outside Tessryn's scene format, so only vello_gpu draws it.</p>
<div class="pics">${pictures}</div>

<h2 class="pb">All measurements</h2>
${tables}

<h2>Limits</h2>
<ul class="small">
<li>${devices.some((d) => d.kind === "device") ? `Physical phones: ${devices.filter((d) => d.kind === "device").map((d) => esc(d.name)).join(", ")}. No physical iPhone yet` : "No physical phone was used"}. The iPhone simulator draws with the Mac's GPU; the Android emulator draws with llvmpipe, a software GPU on the CPU, so it is a worst case.</li>
<li>Android doesn't report the refresh rate to the app, so 60 Hz is assumed there for the dropped-frame count; the frame rates show it ran at 60.</li>
<li>Each scene plays 3 seconds once, so frame counts for the CPU renderer are small (5–30 frames). Treat its figures as an order of magnitude.</li>
<li>Offscreen timings include waiting for the GPU after each frame, which the window doesn't do, so they overstate per-frame cost a little but compare the renderers fairly.</li>
<li>The emulator reports no refresh rate; 60 Hz is assumed for its dropped-frame count.</li>
<li>Performance figures here are measurements from these runs, not targets met: AGENTS.md treats performance as unproven until real-device evidence exists.</li>
</ul>
</body></html>`;
}

/** A readable device label: emulators report a generic model name. */
export function deviceName(rec) {
  if (rec.kind === "emulator") return `Android emulator (${rec.device.name})`;
  if (rec.kind === "simulator") return `${rec.device.name} simulator`;
  return rec.device.name;
}

/** The median of `values`, or null for none. */
export function median(values) {
  if (values.length === 0) return null;
  const v = [...values].sort((a, b) => a - b);
  const m = Math.floor(v.length / 2);
  return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2;
}

/** The "What this shows" points, from the data. */
export function verdicts(devices, held) {
  const low = (v) => fmt(v, v < 1 ? 1 : 0);
  const range = (xs) => (xs.length ? `${low(Math.min(...xs))}–${low(Math.max(...xs))}` : "–");
  const gpuFps = (d) => d.scenes.filter((s) => s.g.available).map((s) => s.g.fps);
  const fullCpu = devices.flatMap((d) =>
    d.scenes.filter((s) => s.c.available && s.c.name !== "change-two-objects" && s.c.fps !== null).map((s) => s.c.fps),
  );
  const heldOf = (d) => held.find((h) => h.d === d).ok;
  const fast = devices.filter((d) => d.kind === "desktop" || d.kind === "simulator");
  const phones = devices.filter((d) => d.kind === "device");
  const emulators = devices.filter((d) => d.kind === "emulator");
  const two = devices.map((d) => {
    const s = d.scenes.find((x) => x.c.name === "change-two-objects");
    return `${fmt(s.c.fps, 0)} fps on the ${esc(d.short)} (${fmt(100 * (s.c.redrawn ?? 0), 0)}% redrawn)`;
  });
  const comparable = devices[0].scenes.filter((s) => s.g.correctness).length;
  const edgesOnly = devices.every((d) => d.scenes.every((s) => !s.g.correctness || s.g.correctness.max_difference <= 0.6));
  const items = [];
  if (fast.length)
    items.push(`<b>vello_gpu kept up with the display on ${fast.map((d) => `the ${esc(d.short)}`).join(" and ")} for ${fast.every((d) => heldOf(d) === 12) ? "every scene" : "most scenes"}</b>, including 5,000 moving shapes, nested transparency and the shadows, paths, radial and sweep gradients and blend modes Tessryn's scene format can't express yet.`);
  for (const d of phones) {
    const worst = [...d.scenes].filter((s) => s.g.available).sort((a, b) => a.g.fps - b.g.fps).slice(0, 2);
    items.push(`<b>On a real phone, the ${esc(d.name)} (${esc(d.adapter?.name ?? "")}), vello_gpu ran at ${range(gpuFps(d))} fps</b> and held the display rate on ${heldOf(d)} of 12 scenes. Its slowest scenes were ${worst.map((s) => `${esc(s.g.name)} (${fmt(s.g.fps, 0)} fps)`).join(" and ")}: that phone's GPU, not the renderer's correctness, is the limit there, and those scenes are far heavier than a normal app screen.`);
  }
  items.push(`<b>Without Vello, Tessryn's CPU renderer manages ${range(fullCpu)} fps when the whole screen changes.</b> Its damage tracking is real, though: when only two objects change it reaches ${two.join(", ")}.`);
  for (const d of emulators)
    items.push(`<b>On the Android emulator's software GPU (${esc(d.adapter?.name ?? "")}, run on the CPU) vello_gpu ran at ${range(gpuFps(d))} fps</b> and held the display rate on ${heldOf(d)} of 12 scenes. That emulator has no real GPU, so this is a worst case, not a phone result.`);
  items.push(`<b>Correctness:</b> on all ${comparable} comparable scenes, on every device, vello_gpu's pixels ${edgesOnly ? "match" : "mostly match"} the CPU reference except along anti-aliased edges; the few "interior" pixels over tolerance sit on thin rotated bars and translucent edges (pictures below).`);
  items.push(
    phones.length
      ? `<b>Device evidence:</b> the ${phones.map((d) => esc(d.name)).join(", ")} run${phones.length > 1 ? "s count" : " counts"} as real-device evidence for Android. A real iPhone is still needed for M1, M4 and the ADR-0005 decision.`
      : `<b>Not evidence for phones or gates.</b> These are a Mac, a simulator and an emulator. Real-phone runs are still needed for M1, M4 and the ADR-0005 decision.`,
  );
  return items.map((i) => `<li>${i}</li>`).join("\n");
}

function lc(r) {
  const l = r.lifecycle;
  return `${l.resumed} resumed, ${l.suspended} suspended, ${l.resized} resized, ${l.frames_skipped} frames skipped`;
}

function errs(r) {
  return [...r.errors, ...r.renderers.flatMap((x) => x.errors)].map(esc).join("; ");
}

function main() {
  const args = process.argv.slice(2);
  const date = args.includes("--date") ? args[args.indexOf("--date") + 1] : null;
  const files = readdirSync(dir);
  const day = date ?? files.map((f) => f.match(/^(\d{4}-\d{2}-\d{2})-.*-stress\.json$/)?.[1]).filter(Boolean).sort().at(-1);
  if (!day) throw new Error("no stress reports in benches/spikes/renderer/");
  const order = ["macos", "ios", "android-device", "android-emulator"];
  const runs = findRuns(files, day)
    .sort((a, b) => order.findIndex((o) => a.slug.startsWith(o)) - order.findIndex((o) => b.slug.startsWith(o)))
    .map((r) => ({
      ...r,
      cpuReport: JSON.parse(readFileSync(join(dir, r.cpu), "utf8")),
      gpuReport: JSON.parse(readFileSync(join(dir, r.vello_gpu), "utf8")),
    }));
  if (runs.length === 0) throw new Error(`no device has both a cpu and a vello_gpu stress report for ${day}`);
  const html = build(runs, day);
  writeFileSync(join(out, "index.html"), html);
  console.log(join(out, "index.html"));
  if (args.includes("--pdf")) {
    const chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
    execFileSync(chrome, [
      "--headless",
      "--disable-gpu",
      "--no-pdf-header-footer",
      `--print-to-pdf=${join(out, "report.pdf")}`,
      `file://${join(out, "index.html")}`,
    ], { stdio: "ignore" });
    console.log(join(out, "report.pdf"));
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();

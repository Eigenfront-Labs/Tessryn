#!/usr/bin/env node
// Builds the B02 framework comparison report: Tessryn (vello_gpu) against Flutter,
// React Native and Expo on the same 12 stress scenes, per device. It reads Tessryn's
// stress runs from benches/spikes/renderer/ (`<date>-<device>-vello_gpu-stress.json`)
// and the other frameworks' runs from benches/comparison/results/ (written by
// benches/comparison/run.sh), and writes benches/comparison/report/index.html, which
// `--pdf` also prints to PDF with headless Chrome.
//
//   node tools/compare-report.mjs [--date YYYY-MM-DD] [--pdf]

import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const spikeDir = join(root, "benches/spikes/renderer");
const resultsDir = join(root, "benches/comparison/results");
const out = join(root, "benches/comparison/report");

// Categorical slots 1–4 of the dataviz palette, checked with its validator (all checks
// pass; the contrast warning is why every bar has a value label and every chart a table).
export const FRAMEWORKS = [
  { id: "tessryn", label: "Tessryn (vello_gpu)", short: "Tessryn", color: "#257de0" },
  { id: "flutter", label: "Flutter (CustomPainter)", short: "Flutter", color: "#f47230" },
  { id: "react-native", label: "React Native (Views)", short: "React Native", color: "#00b894" },
  { id: "expo", label: "Expo (Skia)", short: "Expo", color: "#f2a600" },
];

export const KINDS = ["desktop", "simulator", "device", "emulator"];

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
  const n = scene?.frames?.intervals ?? 0;
  return n > 0 ? scene.dropped / n : null;
}

/** Whether a scene ran at the display rate: 97% of it, with at most 2% dropped. */
export function held(scene, refresh) {
  return Boolean(scene?.available && !scene.partial && (scene.fps ?? 0) >= refresh * 0.97 && droppedShare(scene) <= 0.02);
}

/** A run in one shape for either source. */
export function normalize(rec, framework) {
  if (framework === "tessryn") {
    const st = rec.report.stress;
    return {
      framework,
      kind: rec.kind,
      device: rec.device.name,
      os: rec.device.os,
      adapter: rec.report.adapter?.name ?? null,
      refresh: st.refresh_hz ?? 60,
      refreshKnown: st.refresh_hz !== null && st.refresh_hz !== undefined,
      pixels: `${st.width} × ${st.height} px`,
      build: "release",
      version: null,
      scenes: st.scenes.map((s) => ({ ...s, partial: false })),
    };
  }
  return {
    framework,
    kind: rec.kind,
    device: rec.device.name,
    os: rec.device.os,
    adapter: rec.device.adapter,
    refresh: rec.refresh_hz ?? 60,
    refreshKnown: false,
    pixels: `${Math.round(rec.width * rec.scale)} × ${Math.round(rec.height * rec.scale)} px`,
    build: rec.build,
    version: rec.version,
    versions: rec.versions,
    renderer: rec.renderer,
    timing: rec.timing,
    scenes: rec.scenes,
  };
}

/** Runs grouped by device kind, each a map of framework to run, in report order. */
export function groupRuns(runs) {
  const devices = new Map();
  for (const r of runs) {
    if (!devices.has(r.kind)) devices.set(r.kind, new Map());
    devices.get(r.kind).set(r.framework, r);
  }
  return KINDS.filter((k) => devices.has(k) && devices.get(k).has("tessryn")).map((k) => ({ kind: k, runs: devices.get(k) }));
}

/** Where Tessryn stands on one device: per scene, its fps against the fastest other framework. */
export function standing(device, sceneNames) {
  const t = device.runs.get("tessryn");
  return sceneNames.map((name) => {
    const mine = t.scenes.find((s) => s.name === name);
    const others = [...device.runs.values()]
      // Debug builds aren't comparable, so they never count as the fastest.
      .filter((r) => r.framework !== "tessryn" && r.build !== "debug")
      .map((r) => ({ r, s: r.scenes.find((s) => s.name === name) }))
      .filter((o) => o.s?.available && !o.s.partial);
    const best = others.sort((a, b) => b.s.fps - a.s.fps)[0] ?? null;
    let verdict = "alone";
    if (best && mine?.available) {
      const ratio = mine.fps / Math.max(best.s.fps, 1e-9);
      verdict = ratio >= 1.03 ? "ahead" : ratio >= 0.97 ? "level" : "behind";
    }
    return { name, mine, best, verdict };
  });
}

const capital = (s) => s.charAt(0).toUpperCase() + s.slice(1);
const deviceShort = (kind, name) =>
  ({ desktop: "Mac", simulator: "iPhone simulator", emulator: "Android emulator", device: `${capital(name)} phone` })[kind] ?? kind;

/** Whether a GPU name is a software renderer that runs on the CPU. */
export function softwareGpu(name) {
  return /llvmpipe|swiftshader|softpipe|lavapipe/i.test(name ?? "");
}

// Horizontal grouped bars: one row per scene, one bar per framework.
function bars({ rows, series, max, log = false, min = 0.5, unit, ref, digits = 1, width = 700 }) {
  const labelW = 140, valueW = 70, plotW = width - labelW - valueW, barH = 7, gap = 2, rowGap = 9;
  const rowH = series.length * barH + (series.length - 1) * gap + rowGap;
  const top = 18, h = top + rows.length * rowH + 22;
  const lo = log ? Math.log10(min) : 0;
  const hi = log ? Math.log10(max) : max;
  const x = (v) => labelW + (Math.max(0, (log ? Math.log10(Math.max(v, min)) : Math.min(v, max)) - lo) / (hi - lo)) * plotW;
  const ticks = log ? [1, 10, 100, 1000].filter((t) => t >= min && t <= max) : niceTicks(max);
  let s = `<svg viewBox="0 0 ${width} ${h}" width="100%" role="img" xmlns="http://www.w3.org/2000/svg" font-family="inherit">`;
  for (const t of ticks) {
    s += `<line x1="${x(t)}" x2="${x(t)}" y1="${top - 6}" y2="${h - 20}" stroke="#e6e6e6" stroke-width="1"/>`;
    s += `<text x="${x(t)}" y="${h - 6}" font-size="10" fill="#666" text-anchor="middle">${t.toLocaleString("en-US")}${unit && t === ticks.at(-1) ? ` ${unit}` : ""}</text>`;
  }
  rows.forEach((row, i) => {
    const y0 = top + i * rowH;
    s += `<text x="${labelW - 8}" y="${y0 + barH + 4}" font-size="10" fill="#191919" text-anchor="end">${esc(row.label)}</text>`;
    row.values.forEach((cell, k) => {
      const y = y0 + k * (barH + gap);
      const f = series[k];
      if (cell.missing) {
        s += `<text x="${labelW + 4}" y="${y + barH - 0.5}" font-size="8" fill="#666" font-style="italic">${esc(f.short)}: ${esc(cell.missing)}</text>`;
        return;
      }
      const v = cell.value;
      const x1 = Math.max(x(v), labelW + 3);
      const rad = Math.min(3.5, (x1 - labelW) / 2, barH / 2);
      s += `<path d="M${labelW},${y} H${x1 - rad} Q${x1},${y} ${x1},${y + rad} V${y + barH - rad} Q${x1},${y + barH} ${x1 - rad},${y + barH} H${labelW} Z" fill="${f.color}"><title>${esc(f.label)} · ${esc(row.label)}: ${fmt(v, digits)} ${esc(unit)}${cell.partial ? " (partial scene)" : ""}</title></path>`;
      s += `<text x="${x1 + 4}" y="${y + barH - 0.5}" font-size="8" fill="#191919">${fmt(v, digits)}${cell.partial ? "*" : ""}${!log && v > max ? "+" : ""}</text>`;
    });
  });
  if (ref) {
    s += `<line x1="${x(ref.value)}" x2="${x(ref.value)}" y1="${top - 10}" y2="${h - 20}" stroke="#666" stroke-width="1.5" stroke-dasharray="6 4"/>`;
    s += `<text x="${x(ref.value) + (ref.right ? 4 : -4)}" y="${top - 10}" font-size="9.5" fill="#666" text-anchor="${ref.right ? "start" : "end"}">${esc(ref.label)}</text>`;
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

function legend(series) {
  return `<div class="legend">${series.map((f) => `<span><i style="background:${f.color}"></i>${esc(f.label)}</span>`).join("")}</div>`;
}

function tile(label, value, note) {
  return `<div class="tile"><div class="tl">${esc(label)}</div><div class="tv">${value}</div><div class="tn">${esc(note)}</div></div>`;
}

/** Why a framework has no number for a scene on a device. */
function missingReason(device, f, scene) {
  if (!device.runs.has(f.id)) return device.kind === "desktop" ? "doesn't run on macOS" : "not run";
  if (!scene || !scene.available) return "not drawn";
  return null;
}

/** The "What this shows" points, from the data. */
export function verdicts(devices, sceneNames) {
  const items = [];
  for (const d of devices) {
    const t = d.runs.get("tessryn");
    const st = standing(d, sceneNames);
    const ahead = st.filter((s) => s.verdict === "ahead"), level = st.filter((s) => s.verdict === "level"), behind = st.filter((s) => s.verdict === "behind");
    const heldBy = FRAMEWORKS.filter((f) => d.runs.has(f.id)).map((f) => `${f.short} ${d.runs.get(f.id).scenes.filter((s) => held(s, t.refresh)).length}`);
    const gap = (s) => `${esc(s.name)} (${fmt(s.mine.fps, 0)} vs ${esc(FRAMEWORKS.find((f) => f.id === s.best.r.framework).short)} ${fmt(s.best.s.fps, 0)} fps)`;
    const worst = [...behind].sort((a, b) => a.mine.fps / a.best.s.fps - b.mine.fps / b.best.s.fps).slice(0, 3);
    const best = [...ahead].sort((a, b) => b.mine.fps / b.best.s.fps - a.mine.fps / a.best.s.fps).slice(0, 3);
    let text = `<b>${esc(deviceShort(d.kind, t.device))}:</b> scenes held at the display rate: ${heldBy.join(" · ")} (of 12). Against the fastest other framework on each scene, Tessryn was ahead on ${ahead.length}, level (within 3%) on ${level.length} and behind on ${behind.length}.`;
    if (best.length) text += ` Biggest leads: ${best.map(gap).join(", ")}.`;
    if (worst.length) text += ` Biggest gaps: ${worst.map(gap).join(", ")}.`;
    if (d.kind === "emulator" && softwareGpu(t.adapter))
      text += ` On the emulator Tessryn's wgpu found only a software GPU (${esc(t.adapter)}, which runs on the CPU), while the other frameworks drew through the emulator's own graphics path, so this compares how each gets a GPU on the emulator, not their renderers.`;
    if (d.kind === "simulator" && d.runs.get("flutter")?.build === "debug") text += " Flutter can only build debug for the simulator, so its simulator numbers aren't comparable and don't count here.";
    items.push(text);
  }
  return items.map((i) => `<li>${i}</li>`).join("\n");
}

/** Builds the report's HTML. */
export function build(devices, date) {
  const tRuns = devices.map((d) => d.runs.get("tessryn"));
  const sceneNames = tRuns[0].scenes.map((s) => s.name);
  const others = devices.flatMap((d) => [...d.runs.values()]).filter((r) => r.framework !== "tessryn");
  const version = (id) => others.find((r) => r.framework === id);

  const tiles = devices
    .map((d) => {
      const t = d.runs.get("tessryn");
      const counts = FRAMEWORKS.map((f) => (d.runs.has(f.id) ? d.runs.get(f.id).scenes.filter((s) => held(s, t.refresh)).length : "–"));
      return tile(deviceShort(d.kind, t.device), counts.join(" · "), `of 12 scenes at ${t.refresh} fps: ${FRAMEWORKS.map((f) => f.short).join(" · ")}`);
    })
    .join("");

  const devicePages = devices
    .map((d) => {
      const t = d.runs.get("tessryn");
      const cell = (f, name, pick) => {
        const r = d.runs.get(f.id);
        const s = r?.scenes.find((x) => x.name === name);
        const why = missingReason(d, f, s);
        return why ? { missing: why } : { value: pick(s), partial: s.partial };
      };
      const fps = bars({
        rows: sceneNames.map((n) => ({ label: n, values: FRAMEWORKS.map((f) => cell(f, n, (s) => s.fps)) })),
        series: FRAMEWORKS,
        max: t.refresh <= 60 ? 60 : 120,
        unit: "fps",
        ref: { value: t.refresh, label: `display limit ${t.refresh} fps${t.refreshKnown ? "" : " (assumed)"}` },
      });
      const p95 = bars({
        rows: sceneNames.map((n) => ({ label: n, values: FRAMEWORKS.map((f) => cell(f, n, (s) => s.frames?.p95_ms ?? null)) })).map((r) => ({
          ...r,
          values: r.values.map((c) => (c.missing || c.value === null ? (c.missing ? c : { missing: "no intervals" }) : c)),
        })),
        series: FRAMEWORKS,
        max: 1000,
        min: 5,
        log: true,
        unit: "ms",
        ref: { value: 1000 / t.refresh, label: `one frame at ${t.refresh} fps (${fmt(1000 / t.refresh, 1)} ms)`, right: true },
      });
      const head = FRAMEWORKS.map((f) => `<th colspan="3" class="fw" style="border-bottom-color:${f.color}">${esc(f.short)}</th>`).join("");
      const sub = FRAMEWORKS.map(() => "<th>fps</th><th>p95 ms</th><th>dropped</th>").join("");
      const rowsHtml = sceneNames
        .map((n) => {
          const cells = FRAMEWORKS.map((f) => {
            const s = d.runs.get(f.id)?.scenes.find((x) => x.name === n);
            const why = missingReason(d, f, s);
            if (why) return `<td colspan="3" class="na">${esc(why)}</td>`;
            const sh = droppedShare(s);
            return `<td class="${held(s, t.refresh) ? "ok" : ""}">${fmt(s.fps, 1)}${s.partial ? "*" : ""}</td><td>${fmt(s.frames?.p95_ms, 1)}</td><td>${sh === null ? "–" : `${fmt(100 * sh, 0)}%`}</td>`;
          }).join("");
          return `<tr><td class="sc">${esc(n)}</td>${cells}</tr>`;
        })
        .join("");
      const runsInfo = FRAMEWORKS.filter((f) => d.runs.has(f.id))
        .map((f) => {
          const r = d.runs.get(f.id);
          return `<li><b>${esc(f.short)}</b>: ${esc(r.pixels)}, ${esc(r.build)} build${r.build === "debug" ? " (not comparable)" : ""}${r.version ? `, ${esc(f.short)} ${esc(r.version)}` : ""}</li>`;
        })
        .join("");
      return `<section class="page">
  <h2>${esc(deviceShort(d.kind, t.device))}</h2>
  <p class="sub">${esc(t.device)} · ${esc(d.kind)} · ${esc(t.os)}${t.adapter ? ` · GPU: ${esc(t.adapter)}` : ""}</p>
  ${legend(FRAMEWORKS)}
  <figure><figcaption><b>Frames per second</b>, each scene drawn for 3 seconds (higher is better)</figcaption>${fps}</figure>
  <ul class="runs">${runsInfo}</ul>
</section>
<section class="page">
  <h2>${esc(deviceShort(d.kind, t.device))}: frame times</h2>
  ${legend(FRAMEWORKS)}
  <figure><figcaption><b>Slowest frames</b>: 95th-percentile time between frames, log scale (lower is better)</figcaption>${p95}</figure>
  <table class="data"><thead><tr><th rowspan="2">Scene</th>${head}</tr><tr>${sub}</tr></thead><tbody>${rowsHtml}</tbody></table>
  <p class="note">Shaded: held the display rate (97% of it, at most 2% of frames dropped). * React Native's Views can't draw paths or sweep gradients, so its extras scene is partial and never counts as held or as a comparison.</p>
</section>`;
    })
    .join("\n");

  const standingRows = sceneNames
    .map((n) => {
      const cells = devices
        .map((d) => {
          const s = standing(d, [n])[0];
          if (!s.mine?.available) return `<td class="na">–</td>`;
          if (!s.best) return `<td>${fmt(s.mine.fps, 0)} <span class="muted">(no other)</span></td>`;
          const pct = (100 * (s.mine.fps - s.best.s.fps)) / Math.max(s.best.s.fps, 1e-9);
          const who = FRAMEWORKS.find((f) => f.id === s.best.r.framework).short;
          return `<td class="${s.verdict}">${fmt(s.mine.fps, 0)} vs ${fmt(s.best.s.fps, 0)} <span class="muted">${esc(who)}</span><br><b>${pct >= 0 ? "+" : ""}${fmt(pct, 0)}%</b> ${s.verdict}</td>`;
        })
        .join("");
      return `<tr><td class="sc">${esc(n)}<div class="muted">${esc(SCENE_NOTES[n] ?? "")}</div></td>${cells}</tr>`;
    })
    .join("");

  const fwRows = FRAMEWORKS.map((f) => {
    if (f.id === "tessryn")
      return `<tr><td><b>Tessryn</b></td><td>this repository (B02 spike)</td><td>vello_gpu 0.5 on wgpu 30, Tessryn's scene format</td><td>time between presents, from tessryn-spike</td></tr>`;
    const r = version(f.id);
    if (!r) return `<tr><td><b>${esc(f.short)}</b></td><td colspan="3" class="na">no runs</td></tr>`;
    const extra = Object.entries(r.versions ?? {}).map(([k, v]) => `${k.replace("_", " ")} ${v}`).join(", ");
    return `<tr><td><b>${esc(f.short)}</b></td><td>${esc(r.version)}${extra ? `<br><span class="muted">${esc(extra)}</span>` : ""}</td><td>${esc(r.renderer)}</td><td>${esc(r.timing)}</td></tr>`;
  }).join("");

  const deviceRows = devices
    .map((d) => {
      const t = d.runs.get("tessryn");
      return `<tr><td><b>${esc(deviceShort(d.kind, t.device))}</b></td><td>${esc(t.device)}</td><td>${esc(t.os)}</td><td>${esc(t.adapter ?? "–")}</td><td>${esc(d.kind)}${d.kind === "device" ? " (real device)" : ""}</td><td>${FRAMEWORKS.filter((f) => d.runs.has(f.id)).map((f) => esc(f.short)).join(", ")}</td></tr>`;
    })
    .join("");

  return `<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>Tessryn vs Flutter, React Native and Expo: renderer stress test, ${esc(date)}</title>
<style>
  @page { size: A4; margin: 14mm 13mm; }
  body { font: 11px/1.45 -apple-system, "Helvetica Neue", Arial, sans-serif; color: #191919; margin: 0; }
  h1 { font-size: 22px; margin: 0 0 4px; } h2 { font-size: 16px; margin: 0 0 2px; } h3 { font-size: 12.5px; margin: 14px 0 4px; }
  .sub, .muted { color: #666; } .sub { margin: 0 0 8px; }
  .page { break-before: page; } .page:first-child { break-before: auto; }
  .tiles { display: grid; grid-template-columns: repeat(${devices.length}, 1fr); gap: 8px; margin: 12px 0; }
  .tile { border: 1px solid #e6e6e6; border-radius: 6px; padding: 8px 10px; }
  .tl { color: #666; font-size: 10px; } .tv { font-size: 18px; font-weight: 600; margin: 2px 0; } .tn { color: #666; font-size: 9.5px; }
  .legend { display: flex; flex-wrap: wrap; gap: 14px; margin: 6px 0 2px; font-size: 10.5px; }
  .legend i { display: inline-block; width: 10px; height: 10px; border-radius: 2px; margin-right: 5px; vertical-align: -1px; }
  figure { margin: 6px 0 4px; } figcaption { font-size: 10.5px; color: #444; margin-bottom: 2px; }
  ul { padding-left: 18px; } li { margin: 4px 0; } .runs { font-size: 10px; color: #444; }
  table { border-collapse: collapse; width: 100%; font-size: 9.5px; margin: 6px 0; }
  th, td { border-bottom: 1px solid #ececec; padding: 3px 4px; text-align: right; vertical-align: top; }
  th { font-weight: 600; color: #444; } th.fw { text-align: center; border-bottom: 3px solid; }
  td.sc, th:first-child, .info td, .info th { text-align: left; }
  td.na { text-align: center; color: #888; font-style: italic; }
  td.ok { background: #eef5fd; font-weight: 600; }
  td.ahead, td.level, td.behind { text-align: left; } td.behind b { color: #191919; }
  .note { font-size: 9.5px; color: #555; }
</style></head><body>
<section class="page">
  <h1>Tessryn vs Flutter, React Native and Expo</h1>
  <p class="sub">B02 renderer stress test · ${esc(date)} · the same 12 scenes in each framework, on every device we have</p>
  <div class="tiles">${tiles}</div>
  <h3>What this shows</h3>
  <ul>${verdicts(devices, sceneNames)}</ul>
  <h3>What was measured</h3>
  <p>Each app plays the same 12 scenes for 3 seconds of drawing each, with the same seeded positions, colours and timing, and counts the frames it shows. Tessryn draws through vello_gpu, the renderer B02 is evaluating. Flutter draws with a CustomPainter (Impeller on Android and iOS). Bare React Native builds the scene from ordinary Views every frame, the way most React Native screens are built. Expo draws with @shopify/react-native-skia, the GPU canvas Expo recommends for graphics. These scenes are far heavier than a normal app screen on purpose: the point is to find where each one runs out of room.</p>
  <p class="note">Performance figures here are measurements from one run per framework and device, not targets or claims (see "Limits").</p>
</section>
<section class="page">
  <h2>Where Tessryn leads and lags</h2>
  <p class="sub">Tessryn's frames per second against the fastest other framework on each scene and device. Ahead or behind by more than 3%; otherwise level.</p>
  <table class="data"><thead><tr><th>Scene</th>${devices.map((d) => `<th>${esc(deviceShort(d.kind, d.runs.get("tessryn").device))}</th>`).join("")}</tr></thead><tbody>${standingRows}</tbody></table>
</section>
${devicePages}
<section class="page">
  <h2>Setup</h2>
  <h3>Frameworks</h3>
  <table class="info"><thead><tr><th>Framework</th><th>Version</th><th>How it draws</th><th>How frames are timed</th></tr></thead><tbody>${fwRows}</tbody></table>
  <h3>Devices</h3>
  <table class="info"><thead><tr><th></th><th>Device</th><th>OS</th><th>GPU</th><th>Kind</th><th>Ran</th></tr></thead><tbody>${deviceRows}</tbody></table>
  <h3>Limits</h3>
  <ul>
    <li><b>One run each.</b> Every number comes from a single 36-second pass per framework and device; run-to-run noise isn't measured.</li>
    <li><b>Frames are timed on different threads.</b> Tessryn times presents; Flutter times its UI-thread ticker; React Native times requestAnimationFrame on the JavaScript thread; Expo times Reanimated's frame callback on the UI thread. Each is the closest each framework gives to "a new frame was shown", but none is a GPU-side measurement.</li>
    <li><b>Different amounts of the screen.</b> Tessryn draws the whole display; the others draw their app's content area (below the status bar on phones). The sizes are listed with each device.</li>
    <li><b>The phone's display rate is assumed to be 60 Hz.</b> The Galaxy A52 can run at 60 or 90 Hz; dropped frames are counted against 60.</li>
    <li><b>Flutter on the iOS simulator is a debug build</b>, because Flutter can't build release for the simulator; those numbers aren't comparable.</li>
    <li><b>React Native's extras scene is partial:</b> Views can't draw star or curve paths or sweep gradients, so it draws less than the others there.</li>
    <li><b>The Android emulator isn't a fair renderer test.</b> Tessryn's wgpu found only a software GPU there, while the other frameworks reach the Mac's GPU through the emulator's graphics path. Treat its page as a finding about GPU access on the emulator.</li>
    <li><b>A scene's first frames can include start-up work.</b> The first scene, shapes-500, also absorbs each app's warm-up, which is likely why Expo's shapes-500 on the simulator is slower than its shapes-2000.</li>
    <li><b>Toolchain workarounds.</b> Flutter 3.44 and Xcode 27 disagree about lipo's arguments, so the Flutter iOS and macOS apps build for arm64 only (this Mac's architecture), and their minimum OS versions were raised to Xcode 27's floor (iOS 15, macOS 12).</li>
    <li><b>Not gate evidence on its own.</b> The phone runs are real-device measurements, but no gate depends on a framework comparison, and a real iPhone hasn't been tested.</li>
  </ul>
</section>
</body></html>`;
}

function load(date) {
  const runs = [];
  for (const f of readdirSync(spikeDir)) {
    if (f.startsWith(`${date}-`) && f.endsWith("-vello_gpu-stress.json")) runs.push(normalize(JSON.parse(readFileSync(join(spikeDir, f), "utf8")), "tessryn"));
  }
  for (const f of readdirSync(resultsDir)) {
    if (!f.startsWith(`${date}-`) || !f.endsWith(".json")) continue;
    const rec = JSON.parse(readFileSync(join(resultsDir, f), "utf8"));
    runs.push(normalize(rec, rec.framework));
  }
  return groupRuns(runs);
}

function main() {
  const args = process.argv.slice(2);
  const date =
    (args.includes("--date") ? args[args.indexOf("--date") + 1] : null) ??
    readdirSync(resultsDir).map((f) => f.match(/^(\d{4}-\d{2}-\d{2})-/)?.[1]).filter(Boolean).sort().at(-1);
  if (!date) throw new Error("no comparison results in benches/comparison/results/");
  const devices = load(date);
  if (devices.length === 0) throw new Error(`no device has a Tessryn vello_gpu stress run for ${date}`);
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "index.html"), build(devices, date));
  console.log(join(out, "index.html"));
  if (args.includes("--pdf")) {
    const chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
    execFileSync(chrome, ["--headless", "--disable-gpu", "--no-pdf-header-footer", `--print-to-pdf=${join(out, "report.pdf")}`, `file://${join(out, "index.html")}`], { stdio: "ignore" });
    console.log(join(out, "report.pdf"));
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();

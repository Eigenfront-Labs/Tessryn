// Generated from benches/comparison/shared/stress.ts by shared/sync.mjs. Don't edit.
// The B02 stress scenes (crates/tessryn-spike/src/stress.rs and extras.rs), ported
// for the React Native comparison apps. Every scene draws the same shapes, colours and
// motion as Tessryn's: positions and sizes come from the same seeded numbers, and the
// scene's frame number advances 60 times a second of drawing.
//
// This file is the source of truth for the JavaScript apps; `sync.mjs` copies it into
// react-native/src and expo/src. Every function that draws is a worklet, so the Skia
// app can run it on Reanimated's UI thread; in plain JavaScript the directive is a
// string and does nothing.

export const SCENES = [
  "shapes-500",
  "shapes-2000",
  "shapes-5000",
  "transparency",
  "gradients",
  "strokes",
  "clip-transform",
  "images",
  "change-two-objects",
  "change-full-screen",
  "change-everything",
  "vello-gpu-extras",
] as const;

/** Seconds of drawing each scene plays. */
export const SCENE_SECONDS = 3;
/** Idle milliseconds between frames that count as a pause, not a frame. */
export const PAUSE_MS = 2000;
/** Slots per object in a seeded table. */
const SLOTS = 32;

export type RGBA = [number, number, number, number];
/** An affine transform: x' = a x + c y + e, y' = b x + d y + f. */
export type Affine = { a: number; b: number; c: number; d: number; e: number; f: number };
export type Blend = "multiply" | "screen" | "overlay" | "difference";

/** What a renderer has to provide to draw the scenes. */
export interface Painter {
  /** Fills the whole window. */
  fill(color: RGBA): void;
  /** A rounded rectangle at `x, y` in the current group. */
  rect(x: number, y: number, w: number, h: number, radius: number, color: RGBA): void;
  /** A rounded rectangle with a linear gradient from `x0, y0` to `x1, y1`. */
  linear(x: number, y: number, w: number, h: number, radius: number, x0: number, y0: number, x1: number, y1: number, stops: [number, RGBA][]): void;
  /** A rounded-rectangle outline. */
  stroke(x: number, y: number, w: number, h: number, radius: number, width: number, color: RGBA): void;
  /** Test image `index` stretched over the rectangle. */
  image(index: number, x: number, y: number, w: number, h: number): void;
  /** Starts a group: transform, then clip (in the group's space), then opacity. */
  push(transform: Affine | null, clip: [number, number, number, number] | null, opacity: number): void;
  pop(): void;
  // Extras: features outside Tessryn's scene format. Return false if unsupported.
  shadow(x: number, y: number, w: number, h: number, radius: number, blur: number, color: RGBA): boolean;
  star(at: Affine, points: number, outer: number, inner: number, from: RGBA, to: RGBA): boolean;
  curve(p0: [number, number], p1: [number, number], p2: [number, number], p3: [number, number], width: number, centre: [number, number], stops: RGBA[]): boolean;
  pushBlend(mode: Blend): boolean;
  popBlend(): void;
}

/** Seeded numbers for every (seed, object, slot) the scenes use, made once. */
export type Tables = { [seed: number]: number[] };

const M = (1n << 64n) - 1n;
function mix(x: bigint): bigint {
  let z = (x + 0x9e3779b97f4a7c15n) & M;
  z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & M;
  z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & M;
  return z ^ (z >> 31n);
}

/** `unit(seed, object, slot)` from stress.rs: a number in 0..1, the same every run. */
export function unit(seed: number, object: number, slot: number): number {
  return Number(mix(BigInt(seed) ^ mix(BigInt(object) ^ mix(BigInt(slot)))) >> 40n) / 16777216;
}

/** Computes the seeded tables: objects and slots per seed. */
export function makeTables(): Tables {
  const plan: [number, number, number[]][] = [
    [1, 5000, [1, 2, 3, 4, 5, 6, 10, 11, 12, 13]],
    [2, 1500, [1, 2, 3, 4, 5, 6, 10, 11, 12, 13]],
    [3, 590, [1, 2, 3, 4, 10, 11, 12, 13]],
    [4, 300, [1, 2, 3, 4, 5, 6, 10, 11]],
    [5, 400, [1, 2, 3, 4, 5, 6, 10, 11, 12, 13]],
    [6, 40, [1, 2, 3, 10, 11]],
    [7, 648, [1, 2, 3, 4, 5]],
    [8, 648, [1, 2]],
    [9, 60, [1, 2, 3, 10, 11, 12, 13]],
    [11, 230, Array.from({ length: SLOTS }, (_, i) => i)],
  ];
  const tables: Tables = {};
  for (const [seed, objects, slots] of plan) {
    const t = new Array(objects * SLOTS).fill(0);
    for (let o = 0; o < objects; o++) for (const s of slots) t[o * SLOTS + s] = unit(seed, o, s);
    tables[seed] = t;
  }
  return tables;
}

export function hueRgb(h: number): [number, number, number] {
  "worklet";
  const x = Math.max((h - Math.trunc(h)) * 6, 0);
  const f = (o: number) => {
    const k = (x + o) % 6;
    return Math.min(Math.max(1 - Math.min(Math.max(Math.min(k, 4 - k), 0), 1), 0), 1);
  };
  return [f(5), f(3), f(1)];
}

function hue(h: number, a: number): RGBA {
  "worklet";
  const [r, g, b] = hueRgb(h);
  return [r, g, b, a];
}

const BACKGROUND: RGBA = [24 / 255, 26 / 255, 34 / 255, 1];

/** Which scene plays `elapsed` seconds of drawing in, its frame number, and whether
 * this is the measured first pass. */
export function position(elapsed: number): { index: number; frame: number; first: boolean } {
  "worklet";
  const total = SCENES.length * SCENE_SECONDS;
  const e = Number.isFinite(elapsed) ? Math.max(elapsed, 0) : 0;
  const within = e % total;
  const index = Math.min(Math.floor(within / SCENE_SECONDS), SCENES.length - 1);
  return { index, frame: Math.floor((within - index * SCENE_SECONDS) * 60), first: e < total };
}

// Worklet functions compile to variable assignments, which aren't hoisted: extras has to
// come before drawScene, which calls it, or drawScene captures it as undefined.
/** The vello_gpu-only scene: shadows, star paths with radial gradients, curves with
 * sweep gradients and blend modes (extras.rs). */
function extras(p: Painter, R: Tables, frame: number, w: number, h: number): boolean {
  "worklet";
  const TAU = Math.PI * 2;
  const u = Math.max(Math.min(w, h), 1) / 400;
  const t = frame / 60;
  const r = (object: number, slot: number) => R[11][object * SLOTS + slot];
  let full = true;
  p.fill(BACKGROUND);
  for (let i = 0; i < 24; i++) {
    const cw = (40 + 40 * r(i, 1)) * u;
    const ch = (30 + 30 * r(i, 2)) * u;
    const x = r(i, 3) * (w - cw);
    const y = r(i, 4) * (h - ch);
    const lift = (1 + Math.sin(t * (0.5 + r(i, 5)) + r(i, 6) * TAU)) * 4 * u;
    full = p.shadow(x + lift, y + 2 * lift, cw, ch, 8 * u, 2 + 2 * lift, [0, 0, 0, 0.45]) && full;
    p.rect(x, y, cw, ch, 8 * u, hue(r(i, 7), 1));
  }
  for (let i = 0; i < 40; i++) {
    const outer = (10 + 18 * r(100 + i, 1)) * u;
    const a = t * (r(100 + i, 2) - 0.5) * 2;
    const at: Affine = { a: Math.cos(a), b: Math.sin(a), c: -Math.sin(a), d: Math.cos(a), e: r(100 + i, 3) * w, f: r(100 + i, 4) * h };
    full = p.star(at, 5 + (i % 4), outer, outer * 0.45, hue(r(100 + i, 5), 1), hue(r(100 + i, 5) + 0.4, 0.6)) && full;
  }
  for (let i = 0; i < 30; i++) {
    const o = 200 + i;
    const pt = (slot: number, swing: number): [number, number] => {
      const wobble = Math.sin(t * (0.4 + r(o, slot + 10)) + r(o, slot + 20) * TAU);
      return [r(o, slot) * w + wobble * swing * u, r(o, slot + 1) * h];
    };
    const c = r(o, 31);
    full = p.curve(pt(1, 10), pt(3, 60), pt(5, 60), pt(7, 10), (1 + 5 * r(o, 30)) * u, pt(3, 0), [hue(c, 1), hue(c + 0.5, 1), hue(c, 1)]) && full;
  }
  const blends: Blend[] = ["multiply", "screen", "overlay", "difference"];
  for (let g = 0; g < 4; g++) {
    const cx = (w * (g + 0.5)) / 4;
    const cy = h * 0.82;
    const ok = p.pushBlend(blends[g]);
    full = ok && full;
    for (let k = 0; k < 3; k++) {
      const a = (k / 3) * TAU + t;
      const rr = 22 * u;
      p.rect(cx + Math.cos(a) * 14 * u - rr, cy + Math.sin(a) * 14 * u - rr, 2 * rr, 2 * rr, rr, hue(k / 3, 0.85));
    }
    if (ok) p.popBlend();
  }
  return full;
}

/** What the app measured for one scene on the first pass. */
export type SceneRecord = { name: string; available: boolean; partial: boolean; intervals: number[]; work: number[]; pauses: number; errors?: string[] };

/** Draws frame `frame` of scene `index` on a `w` × `h` (logical pixels) window.
 * Returns false if the painter couldn't draw part of it (an extras feature). */
export function drawScene(p: Painter, R: Tables, index: number, frame: number, w: number, h: number): boolean {
  "worklet";
  const name = SCENES[index];
  const TAU = Math.PI * 2;
  const u = Math.max(Math.min(w, h), 1) / 400;
  const t = frame / 60;
  const r = (seed: number, i: number, slot: number) => R[seed][i * SLOTS + slot];
  const spot = (seed: number, i: number, time: number | null, reach: number): [number, number] => {
    let x = r(seed, i, 10) * w;
    let y = r(seed, i, 11) * h;
    if (time !== null) {
      const speed = 0.5 + 2 * r(seed, i, 12);
      const phase = r(seed, i, 13) * TAU;
      x += Math.sin(time * speed + phase) * reach;
      y += Math.cos(time * speed * 0.8 + phase) * reach;
    }
    return [x, y];
  };
  const rotation = (a: number, s: number, x: number, y: number): Affine => ({
    a: Math.cos(a) * s,
    b: Math.sin(a) * s,
    c: -Math.sin(a) * s,
    d: Math.cos(a) * s,
    e: x,
    f: y,
  });
  const shapes = (n: number, time: number | null, seed: number, highlight: number | null) => {
    for (let i = 0; i < n; i++) {
      const sw = (4 + 20 * r(seed, i, 1)) * u;
      const circle = r(seed, i, 2) < 0.4;
      const sh = circle ? sw : (4 + 20 * r(seed, i, 3)) * u;
      const radius = circle ? sw / 2 : (r(seed, i, 4) * Math.min(sw, sh)) / 2;
      const colour = highlight !== null && (i === 7 || i === 8) ? hue(highlight / 30 + i * 0.5, 1) : hue(r(seed, i, 5), 0.6 + 0.4 * r(seed, i, 6));
      const [x, y] = spot(seed, i, time, 30 * u);
      p.rect(x - sw / 2, y - sh / 2, sw, sh, radius, colour);
    }
  };

  if (name === "vello-gpu-extras") return extras(p, R, frame, w, h);

  if (name === "change-full-screen") {
    const c = hue(frame / 120, 1);
    p.fill([0.15 + 0.2 * c[0], 0.15 + 0.2 * c[1], 0.15 + 0.2 * c[2], 1]);
  } else {
    p.fill(BACKGROUND);
  }

  switch (name) {
    case "shapes-500":
      shapes(500, t, 1, null);
      break;
    case "shapes-2000":
      shapes(2000, t, 1, null);
      break;
    case "shapes-5000":
      shapes(5000, t, 1, null);
      break;
    case "change-two-objects":
      shapes(1500, null, 2, frame);
      break;
    case "change-full-screen":
      shapes(1500, null, 2, null);
      break;
    case "change-everything":
      shapes(1500, t, 2, null);
      break;
    case "transparency":
      for (let layer = 0; layer < 6; layer++) {
        p.push(null, null, 0.7);
        for (let half = 0; half < 2; half++) {
          if (half === 1) p.push(null, null, 0.6);
          for (let i = 0; i < 40; i++) {
            const k = layer * 100 + half * 50 + i;
            const sw = (20 + 60 * r(3, k, 1)) * u;
            const [x, y] = spot(3, k, t, 40 * u);
            p.rect(x - sw / 2, y - sw / 2, sw, sw, (sw * r(3, k, 2)) / 2, hue(r(3, k, 3), 0.3 + 0.2 * r(3, k, 4)));
          }
          if (half === 1) p.pop();
        }
        p.pop();
      }
      break;
    case "gradients":
      for (let i = 0; i < 300; i++) {
        const gw = (10 + 30 * r(4, i, 1)) * u;
        const gh = (10 + 30 * r(4, i, 2)) * u;
        const [x, y] = spot(4, i, null, 0);
        const angle = t * (0.5 + r(4, i, 3)) + r(4, i, 4) * TAU;
        const dx = (Math.cos(angle) * gw) / 2;
        const dy = (Math.sin(angle) * gh) / 2;
        const h0 = r(4, i, 5);
        p.linear(x - gw / 2, y - gh / 2, gw, gh, 4 * u * r(4, i, 6), x - dx, y - dy, x + dx, y + dy, [
          [0, hue(h0, 1)],
          [0.5, hue(h0 + 0.33, 0.8)],
          [1, hue(h0 + 0.66, 1)],
        ]);
      }
      break;
    case "strokes":
      for (let i = 0; i < 400; i++) {
        const sw = (8 + 30 * r(5, i, 1)) * u;
        const sh = (8 + 30 * r(5, i, 2)) * u;
        const [x, y] = spot(5, i, t, 25 * u);
        p.stroke(x - sw / 2, y - sh / 2, sw, sh, (r(5, i, 3) * Math.min(sw, sh)) / 2, (0.5 + 5.5 * r(5, i, 4)) * u, hue(r(5, i, 5), 0.7 + 0.3 * r(5, i, 6)));
      }
      break;
    case "clip-transform":
      for (let i = 0; i < 40; i++) {
        const [x, y] = spot(6, i, null, 0);
        const s = 0.7 + 0.5 * Math.abs(Math.sin(t * (0.5 + r(6, i, 1)) + r(6, i, 2) * 6));
        const half = 30 * u;
        p.push(rotation(t * (0.3 + r(6, i, 3)), s, x, y), [-half, -half, 2 * half, 2 * half], 1);
        for (let k = 0; k < 8; k++) {
          const q = i * 16 + k;
          const sw = (10 + 30 * r(7, q, 1)) * u;
          p.rect((r(7, q, 2) - 0.5) * 80 * u, (r(7, q, 3) - 0.5) * 80 * u, sw, sw * 0.6, r(7, q, 4) * 8 * u, hue(r(7, q, 5), 0.85));
        }
        p.push(rotation(-2 * t, 1, 0, 0), [-half / 2, -half / 2, half, half], 1);
        for (let k = 0; k < 4; k++) {
          const q = i * 16 + k;
          p.rect(-half, (r(8, q, 1) - 0.5) * half, 2 * half, 6 * u, 0, hue(r(8, q, 2), 1));
        }
        p.pop();
        p.pop();
      }
      break;
    case "images":
      for (let i = 0; i < 60; i++) {
        const sw = (20 + 50 * r(9, i, 1)) * u;
        const [x, y] = spot(9, i, t, 20 * u);
        p.push(rotation(t * (r(9, i, 2) - 0.5), 1, x, y), null, 1);
        p.image(i % 4, -sw / 2, -sw / 2, sw, sw * (0.6 + 0.4 * r(9, i, 3)));
        p.pop();
      }
      break;
  }
  return true;
}


/** Records frames on the first pass, the same way tessryn-spike's Playback does: a
 * scene's first frame has no interval, a pause (idle over PAUSE_MS) is counted but
 * isn't a frame time, and pauses don't advance the drawing clock. */
export function makeRecorder() {
  const scenes: SceneRecord[] = SCENES.map((name) => ({ name, available: true, partial: false, intervals: [], work: [], pauses: 0 }));
  let last = -1;
  let drawing = 0;
  return {
    scenes,
    /** Seconds of drawing so far. */
    drawing: () => drawing,
    /** A frame of scene `index`, `intervalMs` after the last one, `workMs` of it drawing. */
    record(index: number, first: boolean, intervalMs: number | null, workMs: number, partial: boolean) {
      const paused = intervalMs !== null && intervalMs - Math.max(workMs, 0) > PAUSE_MS;
      if (intervalMs !== null && !paused) drawing += intervalMs / 1000;
      if (!first) {
        last = -1;
        return;
      }
      const s = scenes[index];
      if (partial) s.partial = true;
      if (paused) s.pauses++;
      if (last === index && intervalMs !== null && !paused) s.intervals.push(round(intervalMs));
      s.work.push(round(workMs));
      last = index;
    },
    completed: () => drawing >= SCENES.length * SCENE_SECONDS,
  };
}

function round(ms: number) {
  return Math.round(ms * 1000) / 1000;
}

/** Prints the report in lines short enough for logcat and the iOS log:
 * `TSTRESS <part>/<parts> <text>`. */
export function emit(report: unknown, log: (line: string) => void) {
  const text = JSON.stringify(report);
  const size = 800;
  const parts = Math.ceil(text.length / size);
  const id = Math.floor(Math.random() * 1e9).toString(36);
  for (let i = 0; i < parts; i++) log(`TSTRESS ${id} ${i + 1}/${parts} ${text.slice(i * size, (i + 1) * size)}`);
}

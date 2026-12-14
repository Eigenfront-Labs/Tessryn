"use client";
import { gsap } from "../useGsap";

/**
 * Line illustrations for the seven architecture plates, one per layer, drawn in the plate's
 * ink colour (currentColor). Each has a GSAP timeline that plays while its layer is selected.
 * Every animated element carries an `il-*` marker class; timelines look them up inside the plate.
 */

const S = { fill: "none", stroke: "currentColor", strokeWidth: 2.2, strokeLinecap: "round", strokeLinejoin: "round" } as const;

// Render layer: a pixel grid with the cells inside a triangle marked, computed once.
const TRI: [number, number][] = [[60, 12], [100, 86], [20, 86]];
function inTriangle(x: number, y: number): boolean {
  const [[ax, ay], [bx, by], [cx, cy]] = TRI;
  const d1 = (x - bx) * (ay - by) - (ax - bx) * (y - by);
  const d2 = (x - cx) * (by - cy) - (bx - cx) * (y - cy);
  const d3 = (x - ax) * (cy - ay) - (cx - ax) * (y - ay);
  return !((d1 < 0 || d2 < 0 || d3 < 0) && (d1 > 0 || d2 > 0 || d3 > 0));
}
const PIXELS = Array.from({ length: 8 * 8 }, (_, k) => {
  const x = 20 + (k % 8) * 10, y = 10 + Math.floor(k / 8) * 10;
  return { x, y, inside: inTriangle(x + 4, y + 4) };
});

function App() {
  return (
    <>
      <rect x="36" y="4" width="48" height="92" rx="9" {...S} />
      <line x1="54" y1="10" x2="66" y2="10" {...S} />
      {[0, 1, 2, 3].map((k) => (
        <g key={k} className="il-row">
          <rect x="43" y={22 + k * 17} width="9" height="9" rx="2.5" {...S} />
          <line x1="58" y1={26.5 + k * 17} x2={k % 2 ? 70 : 77} y2={26.5 + k * 17} {...S} />
        </g>
      ))}
      <path className="il-tick" d="M44.8 43.5 L47.3 46 L50.8 40.8" {...S} />
    </>
  );
}

function Sdk() {
  return (
    <>
      <path className="il-l" d="M40 26 L20 50 L40 74" {...S} strokeWidth={3} />
      <path className="il-r" d="M80 26 L100 50 L80 74" {...S} strokeWidth={3} />
      <line className="il-slash" x1="68" y1="22" x2="52" y2="78" {...S} strokeWidth={3} />
      {[48, 60, 72].map((x) => <circle key={x} className="il-spark" cx={x} cy="92" r="2.4" fill="currentColor" opacity="0" />)}
    </>
  );
}

const NODES: [number, number][] = [[16, 50], [56, 18], [56, 82], [100, 50]];
function Runtime() {
  return (
    <>
      <path d="M16 50 L56 18 L100 50 M16 50 L56 82 L100 50 M56 18 L56 82" {...S} strokeDasharray="3 5" />
      {NODES.map(([x, y], k) => <circle key={k} className="il-node" cx={x} cy={y} r="7" {...S} fill="currentColor" fillOpacity="0.12" />)}
      <circle className="il-pulse" cx="0" cy="0" r="4" fill="currentColor" opacity="0" />
      <circle className="il-pulse" cx="0" cy="0" r="4" fill="currentColor" opacity="0" />
    </>
  );
}

function Layout() {
  return (
    <>
      <rect x="10" y="10" width="100" height="80" rx="5" {...S} />
      <rect className="il-a" x="18" y="18" width="40" height="64" rx="3" {...S} fill="currentColor" fillOpacity="0.12" />
      <rect className="il-b" x="64" y="18" width="38" height="28" rx="3" {...S} />
      <rect className="il-c" x="64" y="52" width="38" height="30" rx="3" {...S} />
    </>
  );
}

function Scene() {
  return (
    <>
      <path d="M60 18 L30 50 M60 18 L90 50 M30 50 L18 82 M30 50 L42 82" {...S} />
      <circle cx="60" cy="16" r="7" {...S} fill="currentColor" fillOpacity="0.12" />
      <rect className="il-square" x="23" y="43" width="14" height="14" rx="2" {...S} />
      <path d="M90 42 L98 56 L82 56 Z" {...S} />
      <circle cx="18" cy="84" r="5" {...S} />
      <circle cx="42" cy="84" r="5" {...S} />
      <rect className="il-damage" x="8" y="34" width="46" height="60" rx="4" {...S} strokeDasharray="5 5" opacity="0" />
    </>
  );
}

function Render() {
  return (
    <>
      {PIXELS.map((p, k) => (
        <rect key={k} className={p.inside ? "il-px il-px-in" : "il-px"} x={p.x} y={p.y} width="8" height="8" rx="1.5" fill="currentColor" opacity={p.inside ? 0.28 : 0.08} />
      ))}
      <path d={`M${TRI.map(([x, y]) => `${x} ${y}`).join(" L")} Z`} {...S} />
    </>
  );
}

function Host() {
  return (
    <>
      <g className="il-phone">
        <rect x="12" y="24" width="32" height="62" rx="6" {...S} />
        <rect className="il-screen" x="17" y="32" width="22" height="42" rx="2" fill="currentColor" opacity="0.1" />
      </g>
      <g className="il-desk">
        <rect x="56" y="30" width="54" height="38" rx="4" {...S} />
        <rect className="il-screen" x="61" y="35" width="44" height="28" rx="2" fill="currentColor" opacity="0.1" />
        <path d="M76 68 L74 80 M90 68 L92 80 M68 82 L98 82" {...S} />
      </g>
      <path className="il-wave" d="M44 14 Q60 4 76 14" {...S} opacity="0" />
      <path className="il-wave" d="M50 20 Q60 13 70 20" {...S} opacity="0" />
    </>
  );
}

const ART = [App, Sdk, Runtime, Layout, Scene, Render, Host];

/**
 * Where each illustration sits on its 300×300 plate. The top plate is fully visible, so its
 * drawing sits at the back. A lower plate only shows the band near its front corner that
 * opens up when the plates above it lift, so its drawing sits there, clear of the label.
 */
const SPOTS: Array<{ left: number; top: number; width: number }> = [
  { left: 140, top: 20, width: 132 },
  ...Array.from({ length: 6 }, () => ({ left: 68, top: 206, width: 110 })),
];

export function LayerArt({ index, visible }: { index: number; visible: boolean }) {
  const Art = ART[index];
  const { left, top, width } = SPOTS[index];
  return (
    <svg
      viewBox="0 0 120 100"
      width={width}
      height={(width * 100) / 120}
      className="pointer-events-none absolute overflow-visible transition-opacity duration-500"
      style={{ left, top, opacity: visible ? 1 : 0 }}
      aria-hidden="true"
    >
      <Art />
    </svg>
  );
}

type Build = (tl: gsap.core.Timeline, el: (sel: string) => Element[]) => void;

/** One looping timeline per layer. `el` finds marker-classed elements inside that plate. */
const BUILDS: Build[] = [
  // App: rows slide in, then the first task gets ticked.
  (tl, el) => {
    tl.fromTo(el(".il-row"), { x: -10, opacity: 0 }, { x: 0, opacity: 1, duration: 0.35, stagger: 0.1, ease: "power2.out" })
      .fromTo(el(".il-tick"), { strokeDasharray: 14, strokeDashoffset: 14 }, { strokeDashoffset: 0, duration: 0.35, ease: "power1.out" })
      .to({}, { duration: 1.2 });
  },
  // SDK: the brackets open, the slash turns, macro sparks pop.
  (tl, el) => {
    tl.to(el(".il-l"), { x: -8, duration: 0.4, ease: "power2.out" }, 0)
      .to(el(".il-r"), { x: 8, duration: 0.4, ease: "power2.out" }, 0)
      .to(el(".il-slash"), { rotation: 180, svgOrigin: "60 50", duration: 0.6, ease: "power2.inOut" }, 0.1)
      .fromTo(el(".il-spark"), { opacity: 0, y: 6 }, { opacity: 1, y: 0, duration: 0.25, stagger: 0.08 }, 0.3)
      .to(el(".il-l, .il-r"), { x: 0, duration: 0.4, ease: "power2.in" }, 1.3)
      .to(el(".il-spark"), { opacity: 0, duration: 0.3 }, 1.3)
      .set(el(".il-slash"), { rotation: 0, svgOrigin: "60 50" }, 1.8)
      .to({}, { duration: 0.4 });
  },
  // Runtime: two signals travel the graph; each node pulses as one passes.
  (tl, el) => {
    const [a, b] = el(".il-pulse");
    const nodes = el(".il-node");
    const pts = (route: number[]) => route.map((k) => ({ x: NODES[k][0], y: NODES[k][1] }));
    tl.set([a, b], { opacity: 1, x: NODES[0][0], y: NODES[0][1] })
      .to(a, { motionPath: { path: pts([0, 1, 3]), curviness: 0 }, duration: 1.1, ease: "none" }, 0)
      .to(b, { motionPath: { path: pts([0, 2, 3]), curviness: 0 }, duration: 1.1, ease: "none" }, 0.15)
      .fromTo(nodes[0], { scale: 1.4 }, { scale: 1, svgOrigin: "16 50", duration: 0.4 }, 0)
      .fromTo(nodes[1], { scale: 1 }, { scale: 1.35, svgOrigin: "56 18", duration: 0.2, yoyo: true, repeat: 1 }, 0.5)
      .fromTo(nodes[2], { scale: 1 }, { scale: 1.35, svgOrigin: "56 82", duration: 0.2, yoyo: true, repeat: 1 }, 0.65)
      .fromTo(nodes[3], { scale: 1 }, { scale: 1.45, svgOrigin: "100 50", duration: 0.25, yoyo: true, repeat: 1 }, 1.1)
      .to([a, b], { opacity: 0, duration: 0.2 }, 1.25)
      .to({}, { duration: 0.5 });
  },
  // Layout: the left column shrinks and the right column reflows into the space.
  (tl, el) => {
    tl.to(el(".il-a"), { attr: { width: 26 }, duration: 0.5, ease: "power2.inOut" }, 0.1)
      .to(el(".il-b, .il-c"), { attr: { x: 50, width: 52 }, duration: 0.5, ease: "power2.inOut" }, 0.1)
      .to(el(".il-b"), { attr: { height: 18 }, duration: 0.4 }, 0.7)
      .to(el(".il-c"), { attr: { y: 42, height: 40 }, duration: 0.4 }, 0.7)
      .to({}, { duration: 0.6 })
      .to(el(".il-a"), { attr: { width: 40 }, duration: 0.5, ease: "power2.inOut" })
      .to(el(".il-b"), { attr: { x: 64, width: 38, height: 28 }, duration: 0.5, ease: "power2.inOut" }, "<")
      .to(el(".il-c"), { attr: { x: 64, y: 52, width: 38, height: 30 }, duration: 0.5, ease: "power2.inOut" }, "<")
      .to({}, { duration: 0.4 });
  },
  // Scene: one node changes, and only its damage rectangle lights up.
  (tl, el) => {
    tl.to(el(".il-square"), { rotation: 45, svgOrigin: "30 50", duration: 0.5, ease: "back.out(2)" }, 0.1)
      .fromTo(el(".il-damage"), { opacity: 0, strokeDashoffset: 0 }, { opacity: 1, strokeDashoffset: -20, duration: 1, ease: "none" }, 0.3)
      .to(el(".il-damage"), { opacity: 0, duration: 0.3 }, 1.4)
      .to(el(".il-square"), { rotation: 0, svgOrigin: "30 50", duration: 0.4 }, 1.6)
      .to({}, { duration: 0.4 });
  },
  // Render: the triangle rasterises row by row.
  (tl, el) => {
    tl.fromTo(el(".il-px-in"), { opacity: 0.08 }, { opacity: 0.9, duration: 0.15, stagger: 0.03, ease: "none" })
      .to({}, { duration: 0.6 })
      .to(el(".il-px-in"), { opacity: 0.28, duration: 0.4 })
      .to({}, { duration: 0.3 });
  },
  // Host: both devices hop, screens light up, the signal arcs pulse.
  (tl, el) => {
    tl.to(el(".il-phone"), { y: -7, duration: 0.25, yoyo: true, repeat: 1, ease: "power2.out" }, 0)
      .to(el(".il-desk"), { y: -7, duration: 0.25, yoyo: true, repeat: 1, ease: "power2.out" }, 0.15)
      .to(el(".il-screen"), { opacity: 0.45, duration: 0.3, stagger: 0.15 }, 0.1)
      .fromTo(el(".il-wave"), { opacity: 0 }, { opacity: 1, duration: 0.25, stagger: 0.12, yoyo: true, repeat: 1 }, 0.3)
      .to(el(".il-screen"), { opacity: 0.1, duration: 0.4 }, 1.1)
      .to({}, { duration: 0.6 });
  },
];

/** Builds the paused, looping timeline for the illustration on `plate`. */
export function buildLayerTimeline(index: number, plate: Element): gsap.core.Timeline {
  const tl = gsap.timeline({ paused: true, repeat: -1, repeatDelay: 0.3 });
  BUILDS[index](tl, (sel) => Array.from(plate.querySelectorAll(sel)));
  return tl;
}

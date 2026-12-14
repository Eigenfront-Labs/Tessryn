"use client";
import { useEffect, useRef, useState } from "react";
import Bird from "../Bird";
import { LayerArt, buildLayerTimeline } from "./LayerArt";
import { Accent, Eyebrow, H2 } from "../ui";
import { gsap, prefersReducedMotion, useGsap } from "../useGsap";
import { WING_ORIGIN } from "../../lib/bird";

const LAYERS = [
  ["App", "Your components and domain logic", "Application code: Compose-style functions and your business logic, all in Rust."],
  ["SDK", "Public SDK and optional macros", "A facade, not a second runtime. Macros come after the macro-free API is proven."],
  ["Runtime", "Composition and reactive runtime", "One UI owner thread, scoped signals, generation-checked IDs and batched transactions."],
  ["Layout", "Constraint layout and hit testing", "Deterministic, no I/O. Lazy lists mount only what's in the viewport plus overscan."],
  ["Scene", "Scene IR and damage tracking", "An immutable, backend-neutral description of each frame. No GPU or OS handles inside."],
  ["Render", "wgpu renderer and reference backend", "Consumes scene snapshots, never calls your code. Bounded atlases and pools."],
  ["Host", "Android, iOS and desktop hosts", "Surfaces, lifecycle, input, IME and accessibility wired to each platform."],
];
const FILLS = ["#F0B987", "#E39A6C", "#C0592C", "#2B7C86", "#1F5D66", "#16444B", "#0F2E33"];
const INKS = ["#071315", "#071315", "#F4EEE3", "#F4EEE3", "#F4EEE3", "#F4EEE3", "#CFDBD8"];
const zFor = (i: number, sel: number) => (LAYERS.length - 1 - i) * 44 + (i < sel ? 70 : 0);

export default function LayerStack() {
  const [sel, setSel] = useState(0);
  const first = useRef(true);
  const desc = useRef<HTMLParagraphElement>(null);
  const art = useRef<gsap.core.Timeline | null>(null);
  const selRef = useRef(0);
  selRef.current = sel;

  const [scope, ctxRef] = useGsap((ctx, reduce) => {
    const plates = gsap.utils.toArray<HTMLElement>(".plate");
    plates.forEach((el, i) => gsap.set(el, { z: zFor(i, 0) }));
    if (reduce) return;
    gsap.from(plates, { z: (i) => 600 + i * 60, opacity: 0, duration: 1.2, ease: "power3.out", stagger: 0.12 });
    gsap.from(".stack3d__bird", { y: -160, x: 120, opacity: 0, duration: 1.1, delay: 1.2, ease: "power2.out" });
    gsap.fromTo(".stack-wing", { rotation: -30 }, { rotation: 0, svgOrigin: WING_ORIGIN, duration: 0.14, repeat: 7, yoyo: true, delay: 1.2 });
    gsap.to(".stack-wing", { rotation: -8, svgOrigin: WING_ORIGIN, duration: 1.4, yoyo: true, repeat: -1, ease: "sine.inOut", delay: 2.4 });
    // Start the first layer's illustration once the stack has landed.
    gsap.delayedCall(2.2, () => playArt(selRef.current));
  });

  /** Reverts the running illustration to rest and starts the one on plate `i`. */
  function playArt(i: number) {
    art.current?.revert();
    art.current = null;
    const root = scope.current;
    const ctx = ctxRef.current;
    if (!root || !ctx || prefersReducedMotion()) return;
    const plate = root.querySelectorAll(".plate")[i];
    if (!plate) return;
    ctx.add(() => {
      art.current = buildLayerTimeline(i, plate).play();
    });
  }

  useEffect(() => {
    if (first.current) { first.current = false; return; }
    const reduce = prefersReducedMotion();
    gsap.utils.toArray<HTMLElement>(".plate", scope.current).forEach((el, i) => gsap.to(el, { z: zFor(i, sel), duration: reduce ? 0 : 0.6, ease: "power3.out" }));
    if (!reduce) gsap.fromTo(desc.current, { opacity: 0, y: 8 }, { opacity: 1, y: 0, duration: 0.4 });
    playArt(sel);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sel, scope]);

  return (
    <div ref={scope} className="mx-auto grid w-full max-w-[1280px] items-center gap-12 px-5 sm:px-8 nav:grid-cols-[minmax(0,1.1fr)_minmax(0,0.9fr)]">
      <div className="relative h-[560px] perspective-[1600px]" aria-hidden="true">
        <div className="absolute top-[52%] left-1/2 -mt-[150px] -ml-[150px] h-[300px] w-[300px] transform-3d [transform:rotateX(58deg)_rotateZ(-42deg)]">
          {LAYERS.map(([short], i) => (
            <div key={short} className="plate absolute inset-0 flex items-end rounded-[22px] border-[1.5px] border-ink/60 p-4.5 font-mono text-[13px] font-medium data-[active=true]:border-paper" data-active={i === sel} style={{ background: FILLS[i], color: INKS[i], transform: `translateZ(${zFor(i, 0)}px)` }} onMouseEnter={() => setSel(i)}>
              <LayerArt index={i} visible={i === 0 || i === sel} />
              {short}
            </div>
          ))}
        </div>
        <Bird width={120} prefix="stack" className="stack3d__bird absolute top-7.5 left-[calc(50%-50px)]" />
      </div>
      <div>
        <Eyebrow>Architecture</Eyebrow>
        <H2>Layer by layer, <Accent>each with one job.</Accent></H2>
        <div className="mt-8 flex flex-col gap-2" role="group" aria-label="Architecture layers">
          {LAYERS.map(([short, name], i) => (
            <button key={short} type="button" className="flex min-h-13 w-full items-center gap-3.5 rounded-[14px] border border-line bg-transparent px-4 text-left text-base font-medium text-text-2 aria-pressed:border-peach aria-pressed:bg-panel-2 aria-pressed:text-paper" aria-pressed={i === sel} onClick={() => setSel(i)} onMouseEnter={() => setSel(i)}>
              <span className="font-mono text-xs font-medium text-peach">0{i + 1}</span>{name}
            </button>
          ))}
        </div>
        <p ref={desc} className="mt-5 min-h-[78px] text-base leading-[1.55] text-muted" aria-live="polite">{LAYERS[sel][2]}</p>
      </div>
    </div>
  );
}

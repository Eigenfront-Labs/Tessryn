"use client";
import Link from "next/link";
import { useRef, type MouseEvent } from "react";
import { BirdParts } from "../Bird";
import { Accent, Arrow, Button, Chip, Display, Eyebrow, Lead } from "../ui";
import { gsap, useGsap } from "../useGsap";
import { WING_ORIGIN } from "../../lib/bird";

// Deterministic geometry so server and client render the same markup.
function makeScene() {
  let seed = 7;
  const rnd = () => { seed = (seed * 16807) % 2147483647; return (seed - 1) / 2147483646; };
  const cx = 320, cy = 280, f = (n: number) => Math.round(n * 10) / 10;
  const rays = Array.from({ length: 96 }, (_, i) => {
    const a = (i / 96) * Math.PI * 2 + rnd() * 0.05;
    const r1 = 165 + rnd() * 30, r2 = r1 + 40 + rnd() * 90;
    return { x1: f(cx + Math.cos(a) * r1), y1: f(cy + Math.sin(a) * r1), x2: f(cx + Math.cos(a) * r2), y2: f(cy + Math.sin(a) * r2), o: f(0.15 + rnd() * 0.35), o2: f(0.3 + rnd() * 0.6), d: f(1 + rnd() * 1.4) };
  });
  const fills = ["#C0592C", "#F0B987", "#2B7C86", "#C0592C", "#F4EEE3"];
  const shards = Array.from({ length: 42 }, (_, i) => {
    const a = rnd() * Math.PI * 2, r = 175 + rnd() * 95, far = 380 + rnd() * 160, s = 3 + rnd() * 6;
    return { pts: `0,${f(-s)} ${f(s * 0.9)},${f(s * 0.7)} ${f(-s * 0.9)},${f(s * 0.7)}`, fill: fills[i % 5], x: f(cx + Math.cos(a) * r), y: f(cy + Math.sin(a) * r), fx: f(cx + Math.cos(a) * far), fy: f(cy + Math.sin(a) * far), rot: Math.round(rnd() * 360) };
  });
  return { rays, shards };
}
const SCENE = makeScene();

interface Tracker {
  px: gsap.QuickToFunc;
  py: gsap.QuickToFunc;
  tilt: gsap.QuickToFunc;
}

export default function Hero({ phase }: { phase: string }) {
  const track = useRef<Tracker>(null);
  const [scope] = useGsap<HTMLElement>((ctx, reduce) => {
    const shards = gsap.utils.toArray<SVGPolygonElement>(".shard");
    if (reduce) {
      shards.forEach((el, i) => gsap.set(el, { x: SCENE.shards[i].x, y: SCENE.shards[i].y, rotation: SCENE.shards[i].rot, opacity: 0.7 }));
      return;
    }
    const intro = gsap.timeline({ defaults: { ease: "power3.out" } });
    intro.from(".hero__copy > *", { y: 28, opacity: 0, duration: 0.9, stagger: 0.08 }, 0)
      .from(".ray", { scale: 0, opacity: 0, svgOrigin: "320 280", duration: 1.4, ease: "expo.out", stagger: { each: 0.004, from: "random" } }, 0.1);
    shards.forEach((el, i) => {
      const s = SCENE.shards[i];
      intro.fromTo(el, { x: s.fx, y: s.fy, rotation: 0, opacity: 0 }, { x: 320, y: 280, rotation: s.rot, opacity: 1, duration: 0.9, ease: "power2.in" }, 0.2 + i * 0.012)
        .to(el, { x: s.x, y: s.y, opacity: 0.75, duration: 1.2, ease: "expo.out" }, 1.15 + i * 0.006);
    });
    intro.from(".hero-body, .hero-legs", { opacity: 0, y: 60, duration: 0.8, ease: "back.out(1.6)" }, 1.0)
      .from(".hero-belly", { opacity: 0, scale: 0, svgOrigin: "420 290", duration: 0.6, ease: "back.out(2)" }, 1.2)
      .from(".hero-wing", { opacity: 0, rotation: -70, svgOrigin: WING_ORIGIN, duration: 1, ease: "elastic.out(1, 0.55)" }, 1.3)
      .from(".hero-eye, .hero-pupil", { opacity: 0, duration: 0.3 }, 1.7)
      .from(".hero__tag", { opacity: 0, scale: 0.6, duration: 0.6, stagger: 0.08, ease: "back.out(2)" }, 1.6);

    gsap.to(".hero-wing", { rotation: -9, svgOrigin: WING_ORIGIN, duration: 1.3, yoyo: true, repeat: -1, ease: "sine.inOut", delay: 2.3 });
    gsap.to(".hero-bob", { y: -10, duration: 2.6, yoyo: true, repeat: -1, ease: "sine.inOut" });
    gsap.to(".rays", { rotation: 360, svgOrigin: "320 280", duration: 220, repeat: -1, ease: "none" });
    gsap.to(".shards", { rotation: -360, svgOrigin: "320 280", duration: 140, repeat: -1, ease: "none" });
    gsap.fromTo(".pulse", { attr: { r: 150 }, opacity: 0.6 }, { attr: { r: 290 }, opacity: 0, duration: 3.2, repeat: -1, stagger: 1.6, ease: "power1.out", delay: 2 });
    gsap.to(".hero__tag", { y: -8, duration: 2.2, yoyo: true, repeat: -1, ease: "sine.inOut", stagger: 0.4 });
    gsap.to(".live-dot", { opacity: 0.25, duration: 0.9, yoyo: true, repeat: -1 });
    track.current = {
      px: gsap.quickTo(".hero-pupil", "x", { duration: 0.4 }),
      py: gsap.quickTo(".hero-pupil", "y", { duration: 0.4 }),
      tilt: gsap.quickTo(".hero-bob", "rotation", { duration: 0.8, ease: "power2" }),
    };
  });

  const onMove = (e: MouseEvent<HTMLDivElement>) => {
    if (!track.current) return;
    const r = e.currentTarget.getBoundingClientRect();
    const nx = (e.clientX - r.left) / r.width - 0.5, ny = (e.clientY - r.top) / r.height - 0.5;
    track.current.px(nx * 16);
    track.current.py(ny * 10);
    track.current.tilt(nx * 6);
  };

  return (
    <section ref={scope} className="mx-auto grid w-full max-w-[1280px] items-center gap-6 px-5 py-18 sm:px-8 nav:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
      <div className="hero__copy relative z-[2] flex flex-col gap-7">
        <Link href="/roadmap/" className="inline-flex items-center gap-2.5 self-start rounded-full border border-line-3 py-1.5 pr-3.5 pl-2 text-sm text-text-2 no-underline hover:border-peach hover:text-paper">
          <span className="inline-flex flex-none items-center gap-1.5 whitespace-nowrap rounded-full bg-panel-2 px-2.5 py-0.5 font-mono text-[11px] uppercase text-peach"><span className="live-dot h-1.5 w-1.5 rounded-full bg-peach" />{phase}</span>
          In development — follow the build
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6" /></svg>
        </Link>
        <Display>Native apps in Rust.<br /><Accent>Proven by tests.</Accent></Display>
        <Lead>Tessryn is an open-source framework for Android and iOS. Write the UI and the logic once in Rust, with no bridge to your core. Every screen can be tested the way a person uses it, without a phone, and every change a coding agent makes is checked by tests it can&apos;t edit.</Lead>
        <div className="flex flex-wrap gap-3">
          <Button href="/docs/">Read the docs <Arrow /></Button>
          <Button href="https://github.com/Eigenfront-Labs/Tessryn" variant="ghost">Star on GitHub</Button>
        </div>
        <Eyebrow className="text-muted-3">Rust 2024 · Android + iOS first · MIT OR Apache-2.0</Eyebrow>
      </div>
      <div className="relative aspect-[640/560] w-full [&>svg]:absolute [&>svg]:inset-0 [&>svg]:overflow-visible" onMouseMove={onMove}>
        <svg viewBox="0 0 640 560" width="100%" height="100%" role="img" aria-label="The Tessryn bird assembling from geometric shards at the centre of a burst of light rays">
          <g className="rays">
            {SCENE.rays.map((r, i) => (
              <g key={i}>
                <line className="ray" x1={r.x1} y1={r.y1} x2={r.x2} y2={r.y2} stroke="#7F9592" strokeOpacity={r.o} strokeWidth="0.8" />
                <circle className="ray" cx={r.x2} cy={r.y2} r={r.d} fill="#CFDBD8" fillOpacity={r.o2} />
              </g>
            ))}
          </g>
          <circle className="pulse" cx="320" cy="280" r="90" fill="none" stroke="#F0B987" opacity="0" />
          <circle className="pulse" cx="320" cy="280" r="90" fill="none" stroke="#F0B987" opacity="0" />
          <circle cx="320" cy="280" r="150" fill="#0C1D20" stroke="#24393C" />
          <g className="shards">
            {SCENE.shards.map((s, i) => <polygon key={i} className="shard" points={s.pts} fill={s.fill} opacity="0" />)}
          </g>
          <g className="hero-bob">
            <g transform="translate(320 282) scale(0.42) translate(-392 -250)">
              <BirdParts prefix="hero" pupil />
            </g>
          </g>
        </svg>
        <Chip className="hero__tag absolute" style={{ left: "4%", top: "18%" }}>Rust 2024</Chip>
        <Chip className="hero__tag absolute" style={{ right: "2%", top: "12%" }}>wgpu · spike</Chip>
        <Chip className="hero__tag absolute" style={{ left: 0, bottom: "22%" }}>Android</Chip>
        <Chip className="hero__tag absolute" style={{ right: "6%", bottom: "16%" }}>iOS</Chip>
        <Chip className="hero__tag absolute" style={{ left: "40%", bottom: "2%" }}>headless tests</Chip>
      </div>
    </section>
  );
}

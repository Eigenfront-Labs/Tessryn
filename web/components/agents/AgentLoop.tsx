"use client";
import { useRef, useState } from "react";
import { BirdGroup } from "../Bird";
import { gsap, prefersReducedMotion, q, useGsap } from "../useGsap";
import { WING_ORIGIN } from "../../lib/bird";

const NODES = [
  ["Intent", "A person writes the requirement and acceptance criteria."],
  ["Agent", "Any coding agent — or a developer — picks up the task."],
  ["Registry", "Versioned contracts generated from compiled types."],
  ["Source", "Plain Rust source and tests. The compiler is authoritative."],
  ["Checks", "Cargo, architecture rules and stable diagnostic codes."],
  ["Run", "Headless runtime with a virtual clock, or a real device."],
  ["Inspect", "Semantic snapshot, bounds and per-phase counters."],
  ["Evidence", "Independent verifier writes the report back to the agent."],
];

export default function AgentLoop() {
  const [sel, setSel] = useState(0);
  const auto = useRef(true);
  const spin = useRef<gsap.core.Tween>(null);
  const selRef = useRef(0);
  selRef.current = sel;

  const [scope] = useGsap((ctx, reduce, root) => {
    if (reduce) return;
    gsap.to(".orbit-wing", { rotation: -26, svgOrigin: WING_ORIGIN, duration: 0.16, yoyo: true, repeat: -1, ease: "sine.inOut" });
    const orbit = q(root, ".orbit");
    spin.current = gsap.to(orbit, {
      rotation: 360, svgOrigin: "300 300", duration: 24, repeat: -1, ease: "none",
      onUpdate: () => {
        const r = Number(gsap.getProperty(orbit, "rotation")) % 360;
        const k = Math.floor(((r + 22.5) % 360) / 45);
        if (auto.current && k !== selRef.current) setSel(k);
      },
    });
    gsap.to(".trail", { rotation: 270, svgOrigin: "300 300", duration: 24, repeat: -1, ease: "none" });
    gsap.from(".loop__node", { scale: 0, opacity: 0, duration: 0.6, stagger: 0.07, ease: "back.out(2)" });
  });

  const pick = (i: number) => {
    auto.current = false;
    spin.current?.pause();
    gsap.killTweensOf(".trail");
    const orbit = scope.current?.querySelector(".orbit");
    if (orbit) gsap.to(orbit, { rotation: i * 45, svgOrigin: "300 300", duration: prefersReducedMotion() ? 0 : 0.8, ease: "power3.inOut" });
    setSel(i);
  };

  return (
    <div ref={scope} className="relative aspect-square w-full max-w-[620px] justify-self-center [&>svg]:absolute [&>svg]:inset-0">
      <svg viewBox="0 0 600 600" width="100%" height="100%" aria-hidden="true">
        <circle cx="300" cy="300" r="230" fill="none" stroke="#24393C" strokeWidth="1.5" strokeDasharray="3 9" />
        <circle className="trail" cx="300" cy="300" r="272" fill="none" stroke="#F0B987" strokeWidth="2" strokeDasharray="120 1589" strokeDashoffset="120" strokeLinecap="round" transform="rotate(-90 300 300)" />
        <circle cx="300" cy="300" r="118" fill="#0C1D20" stroke="#1D3337" />
        <g className="orbit">
          <BirdGroup scale={0.11} prefix="orbit" legs={false} transform="translate(300 28)" />
        </g>
      </svg>
      <div className="absolute top-1/2 left-1/2 flex w-[34%] -translate-1/2 flex-col gap-1.5 text-center" aria-live="polite">
        <span className="font-mono text-xs tracking-[0.08em] text-peach">0{sel + 1} / 08</span>
        <strong className="text-lg leading-[1.2] tracking-[-0.02em]">{NODES[sel][0]}</strong>
        <span className="text-[13px] leading-[1.45] text-muted-2">{NODES[sel][1]}</span>
      </div>
      {NODES.map(([name], i) => {
        const a = (i / 8) * Math.PI * 2 - Math.PI / 2;
        return (
          <button key={name} type="button" className="loop__node absolute flex min-h-11 -translate-1/2 items-center gap-2 whitespace-nowrap rounded-full border border-line-2 bg-panel px-4 text-sm font-medium text-text-2 aria-pressed:border-peach aria-pressed:bg-peach aria-pressed:text-ink" aria-pressed={i === sel} onClick={() => pick(i)}
            style={{ left: `${(50 + Math.cos(a) * 38.3).toFixed(2)}%`, top: `${(50 + Math.sin(a) * 38.3).toFixed(2)}%` }}>
            <span className="font-mono text-[11px] font-medium opacity-70">0{i + 1}</span>{name}
          </button>
        );
      })}
    </div>
  );
}

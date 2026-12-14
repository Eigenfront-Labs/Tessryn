"use client";
import { useEffect, useRef, useState } from "react";
import Bird from "../Bird";
import { Accent, Eyebrow, H2, Lead } from "../ui";
import { gsap, prefersReducedMotion, q, useGsap } from "../useGsap";
import { WING_ORIGIN } from "../../lib/bird";

const CHECKS = [
  "Problem and scope explained; acceptance criterion identified",
  "Dependency boundaries and safety invariants preserved",
  "Tests and the actual command results attached",
  "Performance impact measured, or explicitly pending",
  "status/roadmap.json updated for any framework change",
  "Errors, cleanup, lifecycle, accessibility and platforms considered",
  "New unsafe, public API, dependency or architecture change flagged for review",
];

export default function PrChecklist() {
  const [on, setOn] = useState(() => CHECKS.map(() => false));
  const prev = useRef(0);
  const total = CHECKS.length;
  const count = on.filter(Boolean).length;

  const [scope] = useGsap((ctx, reduce) => {
    if (reduce) return;
    gsap.to(".nest-wing", { rotation: -8, svgOrigin: WING_ORIGIN, duration: 1.3, yoyo: true, repeat: -1, ease: "sine.inOut" });
  });

  useEffect(() => {
    const before = prev.current;
    prev.current = count;
    if (before === count || !scope.current || prefersReducedMotion()) return;
    const nest = q<HTMLElement>(scope.current, ".nest");
    const bird = q<SVGSVGElement>(nest, "svg");
    const wing = q(bird, ".nest-wing");
    const span = nest.offsetWidth - 168;
    gsap.killTweensOf(bird);
    if (count === total) {
      gsap.timeline()
        .to(bird, { x: span * 0.6, y: -40, duration: 0.6, ease: "power2.out" })
        .to(bird, { x: span + 220, y: -150, rotation: -12, duration: 0.9, ease: "power2.in" })
        .set(bird, { x: -200, y: 0, rotation: 0 })
        .to(bird, { x: span, duration: 1, ease: "power3.out" });
      gsap.fromTo(wing, { rotation: 0 }, { rotation: -32, svgOrigin: WING_ORIGIN, duration: 0.12, yoyo: true, repeat: 15 });
    } else {
      gsap.to(bird, { x: (span * count) / total, y: 0, rotation: 0, duration: 0.5, ease: "back.out(1.6)" });
      gsap.fromTo(bird, { y: 0 }, { y: -18, duration: 0.2, yoyo: true, repeat: 1, ease: "sine.out" });
      gsap.fromTo(wing, { rotation: 0 }, { rotation: -28, svgOrigin: WING_ORIGIN, duration: 0.1, yoyo: true, repeat: 3 });
    }
  }, [count, total, scope]);

  return (
    <div ref={scope} className="grid items-start gap-14 nav:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
      <div>
        <Eyebrow>Before you open a PR</Eyebrow>
        <H2>Tick the list. <Accent>Watch it fly.</Accent></H2>
        <Lead className="mt-7">The same checklist applies to human and agent-written pull requests. Record the commands you actually ran; a missing check is blocked, never passed.</Lead>
        <div className="nest relative mt-8 h-50 overflow-hidden rounded-3xl bg-teal">
          <Bird width={120} prefix="nest" className="absolute bottom-5 left-6" />
          <p aria-live="polite" className="absolute top-5 right-6 font-mono text-[13px] font-medium text-peach">{count === total ? "Ready for review" : `${count} of ${total} checked`}</p>
        </div>
      </div>
      <div>
        {CHECKS.map((t, i) => (
          <label key={t} className="flex items-start gap-3.5 border-b border-paper-line py-3.5 text-[17px] leading-[1.45]">
            <input type="checkbox" className="mt-px h-5.5 w-5.5 flex-none accent-rust-paper" checked={on[i]} onChange={() => setOn((v) => v.map((x, j) => (j === i ? !x : x)))} />
            <span>{t}</span>
          </label>
        ))}
      </div>
    </div>
  );
}

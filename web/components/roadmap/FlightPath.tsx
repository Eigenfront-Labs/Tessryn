"use client";
import { useEffect, useRef, useState } from "react";
import { BirdGroup } from "../Bird";
import { Eyebrow, StatusBadge, Toggle, Toggles } from "../ui";
import { gsap, prefersReducedMotion, q, useGsap } from "../useGsap";
import type { Release } from "../../lib/status";
import { WING_ORIGIN } from "../../lib/bird";

const PTS = [[70, 200], [220, 140], [370, 190], [520, 120], [670, 170], [820, 100], [970, 150], [1120, 80]];

function pathFor(n: number) {
  let d = `M${PTS[0][0]},${PTS[0][1]}`;
  for (let i = 1; i < n; i++) {
    const [x0, y0] = PTS[i - 1], [x1, y1] = PTS[i];
    d += ` Q${(x0 + x1) / 2},${Math.min(y0, y1) - 60} ${x1},${y1}`;
  }
  return d;
}

/** Releases along a flight path. The bird starts at the current release (from status/roadmap.json). */
export default function FlightPath({ releases, currentIndex }: { releases: Release[]; currentIndex: number }) {
  const [sel, setSel] = useState(currentIndex);
  const selRef = useRef(currentIndex);
  const len = useRef(0);
  const card = useRef<HTMLDivElement>(null);
  const n = Math.min(releases.length, PTS.length);
  const d = pathFor(n);

  const [scope] = useGsap((ctx, reduce, root) => {
    const done = q<SVGPathElement>(root, ".flight-done");
    len.current = done.getTotalLength();
    gsap.set(done, { strokeDasharray: len.current, strokeDashoffset: len.current * (1 - currentIndex / (n - 1)) });
    gsap.set(".flight-bird", { x: PTS[currentIndex][0], y: PTS[currentIndex][1] });
    if (reduce) return;
    gsap.to(".flight-wing", { rotation: -10, svgOrigin: WING_ORIGIN, duration: 1.2, yoyo: true, repeat: -1, ease: "sine.inOut" });
    gsap.from(".pkg", { y: 20, opacity: 0, duration: 0.5, stagger: 0.03, ease: "power2.out", delay: 0.3 });
  });

  useEffect(() => {
    const from = selRef.current;
    selRef.current = sel;
    if (from === sel || !scope.current) return;
    const reduce = prefersReducedMotion();
    const done = q(scope.current, ".flight-done");
    gsap.to(done, { strokeDashoffset: len.current * (1 - sel / (n - 1)), duration: reduce ? 0 : 1.1, ease: "power2.inOut" });
    const b = q(scope.current, ".flight-bird");
    const [x0, y0] = PTS[from], [x1, y1] = PTS[sel];
    if (reduce) { gsap.set(b, { x: x1, y: y1 }); return; }
    gsap.killTweensOf(b);
    gsap.to(b, { motionPath: { path: [{ x: x0, y: y0 }, { x: (x0 + x1) / 2, y: Math.min(y0, y1) - 60 - Math.abs(sel - from) * 18 }, { x: x1, y: y1 }], curviness: 1.4 }, scaleX: x1 < x0 ? -1 : 1, duration: 0.6 + Math.abs(sel - from) * 0.15, ease: "power2.inOut" });
    gsap.fromTo(q(b, ".flight-wing"), { rotation: 0 }, { rotation: -30, svgOrigin: WING_ORIGIN, duration: 0.12, yoyo: true, repeat: 7 });
    gsap.fromTo(card.current, { opacity: 0, y: 10 }, { opacity: 1, y: 0, duration: 0.45, delay: 0.15 });
  }, [sel, n, scope]);

  const cur = releases[sel];
  return (
    <div ref={scope} className="rounded-[28px] border border-line bg-panel p-7">
      <div className="overflow-x-auto [&_svg]:block [&_svg]:min-w-[760px]">
        <svg viewBox="0 0 1200 300" width="100%" role="img" aria-label={`Flight path through ${n} releases. Tessryn is at ${releases[currentIndex].version}.`}>
          <path d={d} fill="none" stroke="#2E4448" strokeWidth="2" strokeDasharray="4 8" />
          <path className="flight-done" d={d} fill="none" stroke="#F0B987" strokeWidth="3" strokeLinecap="round" />
          {releases.slice(0, n).map((r, i) => {
            const [x, y] = PTS[i];
            const here = i === currentIndex;
            return (
              <g key={r.id}>
                <circle cx={x} cy={y} r="10" fill={i === sel ? "#F0B987" : r.status === "done" ? "#2B7C86" : here ? "#2B7C86" : "#0C1D20"} stroke={i <= Math.max(sel, currentIndex) ? "#F0B987" : "#2E4448"} strokeWidth="2" />
                <text x={x} y={y + 38} textAnchor="middle" fill={i === sel ? "#F4EEE3" : "#A9BCB9"} className="font-sans text-base font-semibold">{r.version}</text>
                <text x={x} y={y + 58} textAnchor="middle" fill={here ? "#F0B987" : "#7F9592"} className="font-mono text-xs font-medium">{here ? "you are here" : r.label}</text>
              </g>
            );
          })}
          <g className="flight-bird">
            <BirdGroup scale={0.1} prefix="flight" transform="translate(0 -30)" />
          </g>
        </svg>
      </div>
      <Toggles className="mt-4" role="group" aria-label="Releases">
        {releases.slice(0, n).map((r, i) => (
          <Toggle key={r.id} aria-pressed={i === sel} onClick={() => setSel(i)}>{r.version}</Toggle>
        ))}
      </Toggles>
      <div ref={card} className="mt-7 grid grid-cols-[repeat(auto-fit,minmax(260px,1fr))] gap-6 border-t border-line pt-7 [&_p]:mt-2.5 [&_p]:text-base [&_p]:leading-[1.55] [&_p]:text-text-2" aria-live="polite">
        <div>
          <Eyebrow className="mt-0!">{cur.version} · {cur.label} · <StatusBadge status={cur.status} /></Eyebrow>
          <h2 className="mt-2.5 text-[28px] font-semibold leading-[1.2] tracking-[-0.03em]">{cur.title}</h2>
          <p className="font-mono text-[13px]! text-muted-2!">{cur.range}</p>
        </div>
        <div><Eyebrow className="mt-0! text-muted-2!">Scope</Eyebrow><p>{cur.scope}</p></div>
        <div><Eyebrow className="mt-0! text-muted-2!">Exit gate</Eyebrow><p>{cur.gate}</p></div>
      </div>
    </div>
  );
}

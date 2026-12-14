"use client";
import { useEffect, useRef, useState } from "react";
import { gsap, prefersReducedMotion } from "../useGsap";
import { Toggle, Toggles } from "../ui";

const PHASES = [
  ["Event", "Host delivers the tap to the UI thread."],
  ["State", "Signals update inside one transaction."],
  ["Compose", "Only the affected scopes re-run."],
  ["Layout", "Measure and place what changed size."],
  ["Paint", "Build an immutable scene snapshot."],
  ["Present", "GPU renders; frame is presented."],
];

const MODES = [
  { id: "paint", label: "Change a colour", lit: [1, 1, 0, 0, 1, 1], note: "A paint-only write skips composition and layout entirely.", counters: "compose ×0 · layout ×0 · paint ×1" },
  { id: "text", label: "Edit a label", lit: [1, 1, 0, 1, 1, 1], note: "Text is re-shaped and re-measured; layout propagates only if its size changes.", counters: "compose ×0 · layout ×1 · paint ×1" },
  { id: "reorder", label: "Reorder a keyed list", lit: [1, 1, 1, 1, 1, 1], note: "Keyed identity keeps each row's state; only the affected scope reconciles.", counters: "compose ×1 · layout ×1 · paint ×1" },
  { id: "idle", label: "Nothing changes", lit: [0, 0, 0, 0, 0, 0], note: "A static screen requests zero frames. No timers, no wake-ups.", counters: "frames requested: 0" },
];

export default function RuntimePhases() {
  const [mode, setMode] = useState(MODES[0]);
  const grid = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!grid.current || prefersReducedMotion()) return;
    const lit = Array.from(grid.current.children).filter((_, i) => mode.lit[i]);
    if (lit.length) gsap.fromTo(lit, { y: 0 }, { y: -10, duration: 0.25, yoyo: true, repeat: 1, ease: "power2.out", stagger: 0.12 });
  }, [mode]);

  return (
    <>
      <Toggles className="mt-12" role="group" aria-label="Kind of change">
        {MODES.map((m) => (
          <Toggle key={m.id} aria-pressed={m.id === mode.id} onClick={() => setMode(m)}>{m.label}</Toggle>
        ))}
      </Toggles>
      <div ref={grid} className="mt-8 grid grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-3">
        {PHASES.map(([name, desc], i) => (
          <div key={name} className="flex min-h-[150px] flex-col gap-2 rounded-[18px] border border-teal p-5 transition-[background,color,opacity] duration-300 data-[lit=false]:opacity-45 data-[lit=true]:bg-teal data-[lit=true]:text-paper" data-lit={Boolean(mode.lit[i])}>
            <span className="font-mono text-xs">0{i + 1}</span>
            <strong className="text-[22px] font-semibold tracking-[-0.02em]">{name}</strong>
            <span className="text-sm leading-[1.45]">{desc}</span>
            <span className="mt-auto font-mono text-xs">{mode.lit[i] ? "● runs" : "○ skipped"}</span>
          </div>
        ))}
      </div>
      <div className="mt-7 flex flex-wrap items-baseline justify-between gap-x-10 gap-y-4 border-t border-paper-line pt-5" aria-live="polite">
        <p className="max-w-[640px] text-lg">{mode.note}</p>
        <p className="font-mono text-sm text-paper-muted">{mode.counters}</p>
      </div>
    </>
  );
}

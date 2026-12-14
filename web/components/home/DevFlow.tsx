"use client";
import { useCallback, useEffect, useRef, useState } from "react";
import { BirdGroup } from "../Bird";
import { Body, Toggle, Toggles } from "../ui";
import { gsap, prefersReducedMotion, useGsap } from "../useGsap";
import { WING_ORIGIN } from "../../lib/bird";

const STATIONS = [[60, 290], [190, 120], [320, 260], [450, 110], [580, 240]];
const LIFT = 34;

const STEPS = [
  { name: "Discover", title: "Discover what exists", body: "The component registry is generated from compiled Rust types, so an agent never invents an API that isn't there.", cmd: "tessryn components --json", tag: "registry",
    out: '{\n  "component_id": "tessryn.widgets.Button",\n  "stability": "experimental",\n  "properties": [\n    { "name": "label", "type": "String", "required": true }\n  ],\n  "events": [{ "name": "on_click", "payload": "()" }],\n  "semantics": { "role": "button", "actions": ["activate"] },\n  "targets": ["android", "ios", "headless"]\n}' },
  { name: "Write", title: "Write plain Rust", body: "Compose-style functions, typed modifiers and scoped signals. No new UI language: the compiler stays the source of truth.", cmd: "edit src/counter.rs", tag: "proposed API",
    out: 'fn counter(cx: &mut ComposeCx) {\n    let count = cx.remember(|| 0_u32);\n    Column::new(Modifier::fill().padding(dp(24.0)))\n        .children(cx, |cx| {\n            Text::dynamic(move |read| {\n                format!("Count: {}", count.get(read))\n            }).mount(cx);\n            Button::new("Increment")\n                .on_click(move |e| count.update(e, |n| *n += 1))\n                .mount(cx);\n        });\n}' },
  { name: "Check", title: "Check with stable diagnostics", body: "Cargo errors wrapped in namespaced codes with source spans, phase and a fix hint. Human text can change; codes don't.", cmd: "tessryn check --json", tag: "diagnostics",
    out: '{\n  "status": "failed",\n  "diagnostics": [{\n    "code": "layout.unbounded_child",\n    "severity": "error",\n    "component": "tessryn.widgets.LazyColumn",\n    "phase": "layout",\n    "source": "src/tasks.rs:42:9",\n    "hint": "Give the list a bounded parent height."\n  }]\n}' },
  { name: "Inspect", title: "Inspect what's really on screen", body: "A debug-only snapshot of nodes, bounds, semantics and per-phase counters. Read-only, redacted, compiled out of release builds.", cmd: "tessryn inspect --json", tag: "debug only",
    out: '{\n  "session": "s-01", "frame_epoch": 42,\n  "node": "task-row:7",\n  "bounds": [16, 228, 358, 52],\n  "semantics": { "role": "checkbox", "checked": true },\n  "phase_counters": {\n    "compose": 0, "layout": 0, "paint": 1\n  },\n  "state": "[redacted]"\n}' },
  { name: "Verify", title: "Verify against tests it can't edit", body: "Requirements are pass, fail, blocked or not-run — and only pass counts. Held-out acceptance tests stay out of the agent's reach.", cmd: "tessryn verify --json", tag: "evidence",
    out: '{\n  "requirement_id": "TASK-ADD-01",\n  "status": "pass",\n  "evidence": [{\n    "kind": "headless-test",\n    "test": "add_task_updates_list",\n    "artifact": "results/test.json"\n  }],\n  "limitations": [\n    "Does not establish device keyboard behavior"\n  ]\n}' },
];

function arc(i: number, j: number) {
  const [x0, y0] = STATIONS[i], [x1, y1] = STATIONS[j];
  const cx = (x0 + x1) / 2, cy = Math.min(y0, y1) - 70;
  return [
    { x: x0, y: y0 - LIFT },
    { x: 0.25 * x0 + 0.5 * cx + 0.25 * x1, y: 0.25 * y0 + 0.5 * cy + 0.25 * y1 - LIFT },
    { x: x1, y: y1 - LIFT },
  ];
}

const FLIGHT_PATH = STATIONS.reduce((d, [x1, y1], i) => {
  if (i === 0) return `M${x1},${y1}`;
  const [x0, y0] = STATIONS[i - 1];
  return `${d} Q${(x0 + x1) / 2},${Math.min(y0, y1) - 70} ${x1},${y1}`;
}, "");

export default function DevFlow() {
  const [step, setStep] = useState(0);
  const [touring, setTouring] = useState(true);
  const stepRef = useRef(0);
  const tour = useRef<gsap.core.Timeline>(null);
  const out = useRef<HTMLPreElement>(null);
  stepRef.current = step;

  const [scope] = useGsap((ctx, reduce) => {
    if (reduce) return;
    gsap.to(".flow-wing", { rotation: -26, svgOrigin: WING_ORIGIN, duration: 0.18, yoyo: true, repeat: -1, ease: "sine.inOut" });
  });

  const bird = () => scope.current?.querySelector(".flow-bird");

  const startTour = useCallback(() => {
    const b = bird();
    if (!b || prefersReducedMotion()) return;
    tour.current?.kill();
    const tl = gsap.timeline({ repeat: -1 });
    const n = STATIONS.length;
    for (let k = 0; k < n; k++) {
      const from = (stepRef.current + k) % n, to = (from + 1) % n;
      tl.to({}, { duration: 2.8 });
      if (to === 0) {
        tl.to(b, { opacity: 0, duration: 0.3 })
          .call(() => { gsap.set(b, { x: STATIONS[0][0], y: STATIONS[0][1] - LIFT }); setStep(0); })
          .to(b, { opacity: 1, duration: 0.3 });
      } else {
        tl.to(b, { motionPath: { path: arc(from, to), curviness: 1.2 }, duration: 1.3, ease: "power2.inOut" });
        tl.call(() => setStep(to), [], "<0.9");
      }
    }
    tour.current = tl;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const b = bird();
    if (b) gsap.set(b, { x: STATIONS[0][0], y: STATIONS[0][1] - LIFT });
    startTour();
    return () => {
      tour.current?.kill();
    };
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (out.current && !prefersReducedMotion()) gsap.fromTo(out.current, { opacity: 0, y: 10 }, { opacity: 1, y: 0, duration: 0.45, ease: "power2.out" });
  }, [step]);

  const jump = (i: number) => {
    tour.current?.kill();
    tour.current = null;
    setTouring(false);
    const b = bird();
    if (b && i !== step) {
      if (prefersReducedMotion()) gsap.set(b, { x: STATIONS[i][0], y: STATIONS[i][1] - LIFT });
      else gsap.to(b, { motionPath: { path: arc(step, i), curviness: 1.2 }, duration: 1.1, ease: "power2.inOut" });
    }
    setStep(i);
  };

  const toggleTour = () => {
    if (touring) { tour.current?.kill(); tour.current = null; setTouring(false); }
    else { setTouring(true); startTour(); }
  };

  const cur = STEPS[step];
  return (
    <div ref={scope}>
      <Toggles className="mt-12" role="group" aria-label="Development steps">
        {STEPS.map((s, i) => (
          <Toggle key={s.name} aria-pressed={i === step} onClick={() => jump(i)}>
            <span className="font-mono text-xs">0{i + 1}</span>{s.name}
          </Toggle>
        ))}
        <Toggle onClick={toggleTour} className="ml-auto">{touring ? "Pause tour" : "Play tour"}</Toggle>
      </Toggles>
      <div className="mt-6 grid gap-6 nav:grid-cols-2">
        <div className="flex flex-col gap-4 rounded-3xl border border-line bg-panel p-6">
          <svg viewBox="0 0 640 380" width="100%" role="img" aria-label="Flight path through five steps: discover, write, check, inspect, verify">
            <path d={FLIGHT_PATH} fill="none" stroke="#2E4448" strokeWidth="2" strokeDasharray="4 8" />
            {STEPS.map((s, i) => {
              const [x, y] = STATIONS[i];
              const active = i === step;
              return (
                <g key={s.name}>
                  <circle cx={x} cy={y} r="22" fill={active ? "#F0B987" : i < step ? "#2B7C86" : "#0C1D20"} stroke={active ? "#F0B987" : "#2E4448"} strokeWidth="2" />
                  <text x={x} y={y + 4} textAnchor="middle" fill={active ? "#071315" : "#CFDBD8"} className="font-mono text-xs font-medium">0{i + 1}</text>
                  <text x={x} y={y + 46} textAnchor="middle" fill={active ? "#F4EEE3" : "#A9BCB9"} className="font-sans text-[15px] font-medium">{s.name}</text>
                </g>
              );
            })}
            <BirdGroup className="flow-bird" scale={0.12} prefix="flow" legs={false} transform={`translate(${STATIONS[0][0]} ${STATIONS[0][1] - LIFT})`} />
          </svg>
          <div className="border-t border-line pt-4">
            <h3 className="text-2xl font-semibold tracking-[-0.03em]">{cur.title}</h3>
            <Body className="mt-4">{cur.body}</Body>
          </div>
        </div>
        <div className="flex min-h-[460px] flex-col overflow-hidden rounded-3xl border border-line bg-code">
          <div className="flex justify-between gap-3 border-b border-line px-5 py-3.5 font-mono text-[13px]"><span><span className="text-peach">$</span> {cur.cmd}</span><span className="text-muted-3">{cur.tag}</span></div>
          <pre ref={out} className="m-0 flex-1 whitespace-pre-wrap p-5 font-mono text-[13px] leading-[1.7] text-text-2">{cur.out}</pre>
          <p className="border-t border-line px-5 py-3 font-mono text-[11px] text-muted-3">Proposed interface · illustrative output · schema 0.1</p>
        </div>
      </div>
    </div>
  );
}

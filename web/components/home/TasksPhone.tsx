"use client";
import Bird from "../Bird";
import { gsap, useGsap } from "../useGsap";
import { WING_ORIGIN } from "../../lib/bird";

const TASKS: ReadonlyArray<readonly [label: string, done: boolean]> = [
  ["Spike wgpu on Android", true],
  ["Spike Metal surface on iOS", false],
  ["Schema envelope fixtures", true],
  ["Generational node IDs", false],
  ["Headless test driver", false],
];

export default function TasksPhone() {
  const [scope] = useGsap((ctx, reduce) => {
    if (reduce) return;
    gsap.to(".phone-wing", { rotation: -10, svgOrigin: WING_ORIGIN, duration: 1.2, yoyo: true, repeat: -1, ease: "sine.inOut" });
    const rows = gsap.utils.toArray<HTMLElement>(".task");
    const tap = gsap.timeline({ repeat: -1, repeatDelay: 0.6 });
    [1, 3, 1, 3].forEach((n, k) => {
      const row = rows[n];
      tap.fromTo(row.querySelector(".task__ripple"), { scale: 0, opacity: 0.6 }, { scale: 1, opacity: 0, duration: 0.6, ease: "power2.out" }, k * 1.8)
        .to(row.querySelector(".task__tick"), { opacity: k < 2 ? 1 : 0, scale: k < 2 ? 1 : 0.4, duration: 0.25, ease: "back.out(3)" }, k * 1.8 + 0.1)
        .fromTo(".phone__count", { color: "#A9502B" }, { color: "#5B6F6E", duration: 1 }, k * 1.8);
    });
  });

  return (
    <div ref={scope} className="relative flex justify-center pt-10">
      <Bird width={96} prefix="phone" className="absolute top-0 left-[calc(50%+40px)]" />
      <div className="flex h-[600px] w-[300px] origin-top flex-col gap-3.5 overflow-hidden rounded-[48px] border-10 border-line bg-paper px-5 pt-10 pb-5 text-teal max-sm:scale-90" role="img" aria-label="Tessryn Tasks phone mockup: a task list with filters and checkboxes">
        <strong className="text-[26px] font-bold tracking-[-0.03em]">Tasks</strong>
        <div className="flex gap-1.5 text-xs [&>span]:rounded-full [&>span]:border [&>span]:border-paper-line [&>span]:px-2.5 [&>span]:py-1"><span className="border-teal! bg-teal text-paper">All</span><span>Active</span><span>Done</span></div>
        <div className="rounded-xl border border-paper-line px-3 py-2.5 text-sm text-paper-muted">Add a task…</div>
        {TASKS.map(([label, done]) => (
          <div key={label} className="task flex items-center gap-3 border-b border-paper-line-2 px-1 py-2.5 text-[15px]">
            <span className="relative grid h-5.5 w-5.5 flex-none place-items-center rounded-[7px] border-2 border-teal">
              <svg className="task__tick" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#A9502B" strokeWidth="3.5" strokeLinecap="round" strokeLinejoin="round" style={{ opacity: done ? 1 : 0 }}><path d="M4 12l5 5L20 6" /></svg>
              <span className="task__ripple absolute h-11 w-11 scale-0 rounded-full bg-peach opacity-0" />
            </span>
            <span>{label}</span>
          </div>
        ))}
        <span className="phone__count mt-auto self-end font-mono text-[11px] text-paper-muted">compose ×0 · layout ×0 · paint ×1</span>
      </div>
    </div>
  );
}

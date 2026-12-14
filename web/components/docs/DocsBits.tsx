"use client";
import { useEffect, useRef, useState, type ReactNode } from "react";
import Bird from "../Bird";
import { gsap, prefersReducedMotion, q } from "../useGsap";
import { WING_ORIGIN } from "../../lib/bird";

/** A code block with a copy button. `copy` is the plain text to copy when it differs from what's shown. */
export function CodeBlock({ children, copy }: { children: ReactNode; copy?: string }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const onCopy = () => {
    if (copy) navigator.clipboard?.writeText(copy).catch(() => {});
    setCopied(true);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setCopied(false), 1600);
  };
  return (
    <div className="relative my-5 rounded-2xl bg-ink text-text-2 [&_pre]:m-0 [&_pre]:overflow-x-auto [&_pre]:whitespace-pre-wrap [&_pre]:px-5.5 [&_pre]:py-5 [&_pre]:font-mono [&_pre]:text-[13.5px] [&_pre]:leading-[1.75]">
      {copy && <button className="absolute top-2.5 right-2.5 min-h-8 rounded-full border border-line-2 bg-panel px-3 font-mono text-xs font-medium text-text-2" type="button" onClick={onCopy}>{copied ? "Copied" : "Copy"}</button>}
      <pre>{children}</pre>
    </div>
  );
}

/** "On this page" list with a bird that perches on the current section. */
export type TocItem = readonly [id: string, label: string];

export function Toc({ items }: { items: ReadonlyArray<TocItem> }) {
  const [active, setActive] = useState(0);
  const nav = useRef<HTMLElement>(null);
  const bird = useRef<HTMLSpanElement>(null);
  const first = useRef(true);

  useEffect(() => {
    const ids = items.map(([id]) => document.getElementById(id)).filter((el): el is HTMLElement => el !== null);
    const io = new IntersectionObserver((entries) => {
      const visible = entries.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
      if (visible[0]) setActive(ids.indexOf(visible[0].target as HTMLElement));
    }, { rootMargin: "-90px 0px -60% 0px" });
    ids.forEach((el) => io.observe(el));
    return () => io.disconnect();
  }, [items]);

  useEffect(() => {
    const link = nav.current?.querySelectorAll("a")[active];
    if (!link || !bird.current) return;
    const y = link.offsetTop + link.offsetHeight / 2 - 9;
    if (first.current || prefersReducedMotion()) {
      first.current = false;
      gsap.set(bird.current, { y });
      return;
    }
    gsap.timeline()
      .to(bird.current, { y, duration: 0.5, ease: "power3.inOut" }, 0)
      .to(bird.current, { x: -10, duration: 0.25, yoyo: true, repeat: 1, ease: "sine.out" }, 0)
      .fromTo(q(bird.current, ".toc-wing"), { rotation: 0 }, { rotation: -30, svgOrigin: WING_ORIGIN, duration: 0.1, yoyo: true, repeat: 3 }, 0);
  }, [active]);

  return (
    <nav ref={nav} aria-label="On this page" className="relative border-l-[1.5px] border-paper-line">
      {items.map(([id, label], i) => (
        <a key={id} href={`#${id}`} aria-current={i === active ? "true" : undefined} className="block py-1.75 pl-4.5 text-sm text-paper-muted! no-underline aria-[current=true]:font-semibold aria-[current=true]:text-teal!" onClick={() => setActive(i)}>{label}</a>
      ))}
      <span ref={bird} className="absolute top-0 -left-3.5 leading-none" aria-hidden="true"><Bird width={26} palette="paper" prefix="toc" legs={false} eye={false} /></span>
    </nav>
  );
}

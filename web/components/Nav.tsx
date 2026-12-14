"use client";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useCallback, useEffect, useRef, useState } from "react";
import Bird from "./Bird";
import { Wrap } from "./ui";
import { gsap, prefersReducedMotion, q } from "./useGsap";
import { WING_ORIGIN } from "../lib/bird";

export const LINKS: ReadonlyArray<readonly [href: string, label: string]> = [
  ["/", "Overview"],
  ["/why/", "Why Tessryn"],
  ["/agents/", "Agent tools"],
  ["/docs/", "Docs"],
  ["/roadmap/", "Roadmap"],
  ["/community/", "Community"],
];

const GITHUB = "https://github.com/Eigenfront-Labs/Tessryn";

function isActive(pathname: string, href: string): boolean {
  return href === "/" ? pathname === "/" : pathname.startsWith(href);
}

export default function Nav({ phase }: { phase?: string }) {
  const pathname = usePathname() || "/";
  const [open, setOpen] = useState(false);
  const links = useRef<HTMLElement>(null);
  const perch = useRef<HTMLSpanElement>(null);

  // The perch bird sits on the header's bottom border under a link and hops between links.
  const perchTo = useCallback((el: HTMLElement | null, instant: boolean) => {
    const bird = perch.current;
    if (!bird) return;
    if (!el) {
      gsap.to(bird, { opacity: 0, duration: 0.2 });
      return;
    }
    const x = el.offsetLeft + el.offsetWidth / 2 - 15;
    if (instant || prefersReducedMotion()) {
      gsap.set(bird, { x, y: 0, opacity: 1 });
      return;
    }
    gsap.killTweensOf(bird);
    gsap.timeline()
      .to(bird, { x, opacity: 1, duration: 0.55, ease: "power3.inOut" }, 0)
      .to(bird, { y: -16, duration: 0.27, ease: "sine.out", yoyo: true, repeat: 1 }, 0)
      .fromTo(q(bird, ".perch-wing"), { rotation: 0 }, { rotation: -28, svgOrigin: WING_ORIGIN, duration: 0.11, yoyo: true, repeat: 3 }, 0);
  }, []);

  const home = useCallback(() => links.current?.querySelector<HTMLElement>('[aria-current="page"]') ?? null, []);

  useEffect(() => {
    setOpen(false);
    perchTo(home(), true);
  }, [pathname, perchTo, home]);

  useEffect(() => {
    if (prefersReducedMotion()) return undefined;
    const tween = gsap.to(".brand-mark .nav-wing", { rotation: -7, svgOrigin: WING_ORIGIN, duration: 1.1, yoyo: true, repeat: -1, ease: "sine.inOut" });
    return () => {
      tween.kill();
    };
  }, []);

  return (
    <header className="sticky top-0 z-50 border-b border-line bg-ink/85 backdrop-blur-md">
      <Wrap className="flex h-18 items-center gap-6">
        <Link href="/" className="brand-mark flex items-center gap-2.5 text-paper no-underline hover:text-paper" aria-label="Tessryn home">
          <Bird width={44} prefix="nav" />
          <span className="text-[23px] font-[650] tracking-[-0.045em]">Tessryn</span>
          {phase && <span className="hidden rounded-full border border-[#3a4f52] px-2.5 py-0.5 font-mono text-[11px] uppercase tracking-[0.06em] text-peach sm:inline">{phase}</span>}
        </Link>
        <nav className="relative ml-4 hidden h-18 items-center nav:flex" aria-label="Main" ref={links} onMouseLeave={() => perchTo(home(), false)}>
          {LINKS.map(([href, label]) => (
            <Link
              key={href}
              href={href}
              className="flex h-18 items-center px-3.5 text-[15px] font-medium text-muted-2 no-underline transition-colors hover:text-paper aria-[current=page]:text-paper"
              aria-current={isActive(pathname, href) ? "page" : undefined}
              onMouseEnter={(e) => perchTo(e.currentTarget, false)}
              onFocus={(e) => perchTo(e.currentTarget, false)}
            >
              {label}
            </Link>
          ))}
          <span ref={perch} className="pointer-events-none absolute bottom-0 left-0 leading-none opacity-0" aria-hidden="true">
            <Bird width={30} prefix="perch" eye={false} />
          </span>
        </nav>
        <div className="ml-auto flex items-center gap-3">
          <a className="hidden min-h-11 items-center gap-2 rounded-full border border-line-2 px-4.5 text-[15px] font-medium text-paper no-underline hover:border-peach hover:text-paper nav:inline-flex" href={GITHUB}>
            <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M9 19c-4.3 1.4-4.3-2.5-6-3m12 5v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.2 4.2 0 0 0-.1-3.2s-1.1-.3-3.5 1.3a12.3 12.3 0 0 0-6.2 0C6.5 2.8 5.4 3.1 5.4 3.1a4.2 4.2 0 0 0-.1 3.2A4.6 4.6 0 0 0 4 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21" /></svg>
            GitHub
          </a>
          <Link className="hidden min-h-11 items-center rounded-full bg-peach px-4.5 text-[15px] font-semibold text-ink no-underline hover:bg-peach-hi hover:text-ink nav:inline-flex" href="/docs/">Read the docs</Link>
          <button className="inline-flex min-h-11 items-center gap-2 rounded-full border border-line-2 bg-transparent px-4.5 text-[15px] font-medium text-paper hover:border-peach nav:hidden" type="button" aria-expanded={open} aria-controls="mobile-nav" onClick={() => setOpen((v) => !v)}>
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h10" /></svg>
            Menu
          </button>
        </div>
      </Wrap>
      {open && (
        <Wrap>
        <nav id="mobile-nav" className="flex flex-col border-t border-line pt-2 pb-6 nav:hidden" aria-label="Mobile">
          {LINKS.map(([href, label]) => (
            <Link key={href} href={href} aria-current={isActive(pathname, href) ? "page" : undefined} className="border-b border-line py-3 text-[22px] font-medium text-paper no-underline aria-[current=page]:text-peach">{label}</Link>
          ))}
          <a className="pt-4 text-[17px] text-peach no-underline" href={GITHUB}>GitHub repository</a>
        </nav>
        </Wrap>
      )}
    </header>
  );
}

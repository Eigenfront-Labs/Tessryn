"use client";
import Link from "next/link";
import Bird from "./Bird";
import { Eyebrow, Wrap } from "./ui";
import { gsap, q, useGsap } from "./useGsap";
import { WING_ORIGIN } from "../lib/bird";

const GITHUB = "https://github.com/Eigenfront-Labs/Tessryn";

export default function Footer() {
  const [scope] = useGsap<HTMLElement>((ctx, reduce, el) => {
    if (reduce) return;
    const bird = q(el, ".footer__bird");
    gsap.set(bird, { opacity: 1 });
    gsap.to(".foot-wing", { rotation: -30, svgOrigin: WING_ORIGIN, duration: 0.16, yoyo: true, repeat: -1, ease: "sine.inOut" });
    gsap.timeline({ repeat: -1, repeatDelay: 5 })
      .fromTo(bird, { x: -80, y: 30 }, { x: () => el.offsetWidth + 80, duration: 7, ease: "none" })
      .to(bird, { y: -30, duration: 1.75, yoyo: true, repeat: 3, ease: "sine.inOut" }, 0);
  });

  return (
    <footer ref={scope} className="relative overflow-hidden border-t border-line bg-ink-3 text-muted-2">
      <Wrap className="relative z-[1] flex flex-wrap gap-12 pt-16 pb-10">
        <div className="flex flex-[1_1_320px] flex-col gap-4 [&>p]:max-w-[340px] [&>p]:text-[15px] [&>p]:leading-relaxed">
          <Link href="/" className="brand-mark flex items-center gap-2.5 text-paper no-underline hover:text-paper">
            <Bird width={44} prefix="foot-static" />
            <span className="text-[23px] font-[650] tracking-[-0.045em]">Tessryn</span>
          </Link>
          <p>Built for agents. Engineered for performance. An open-source Rust framework for native apps, in development.</p>
          <p className="font-mono text-xs text-muted-3">MIT OR Apache-2.0 (proposed)</p>
        </div>
        <div className="flex flex-[0_1_160px] flex-col [&_a]:text-[15px] [&_a]:leading-[2.1] [&_a]:text-muted-2 [&_a]:no-underline [&_a:hover]:text-paper">
          <Eyebrow className="mb-2">Project</Eyebrow>
          <Link href="/why/">Why Tessryn</Link>
          <Link href="/agents/">Agent tools</Link>
          <Link href="/roadmap/">Roadmap</Link>
        </div>
        <div className="flex flex-[0_1_160px] flex-col [&_a]:text-[15px] [&_a]:leading-[2.1] [&_a]:text-muted-2 [&_a]:no-underline [&_a:hover]:text-paper">
          <Eyebrow className="mb-2">Build</Eyebrow>
          <Link href="/docs/">Docs</Link>
          <Link href="/community/">Contributing</Link>
          <Link href="/community/#constitution">Constitution</Link>
        </div>
        <div className="flex flex-[0_1_160px] flex-col [&_a]:text-[15px] [&_a]:leading-[2.1] [&_a]:text-muted-2 [&_a]:no-underline [&_a:hover]:text-paper">
          <Eyebrow className="mb-2">Elsewhere</Eyebrow>
          <a href={GITHUB}>GitHub</a>
          <a href={`${GITHUB}/issues`}>Issues</a>
          <a href={`${GITHUB}/discussions`}>Discussions</a>
        </div>
      </Wrap>
      <div className="-mb-4.5 select-none text-center text-[clamp(96px,19vw,280px)] font-bold leading-[0.78] tracking-[-0.07em] text-panel" aria-hidden="true">Tessryn</div>
      <Bird width={54} prefix="foot" legs={false} className="footer__bird absolute bottom-30 left-0 z-[2] opacity-0" />
    </footer>
  );
}

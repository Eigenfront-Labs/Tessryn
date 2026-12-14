"use client";
import { useEffect, useRef } from "react";
import { BirdParts } from "./Bird";
import { gsap, prefersReducedMotion, q } from "./useGsap";
import { WING_ORIGIN } from "../lib/bird";

/**
 * Replaces the pointer with the Tessryn bird on fine-pointer devices.
 * The beak tip is the hotspot. Touch devices and reduced-motion users keep the system cursor.
 */
export default function BirdCursor() {
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const cur = root.current;
    if (!cur || prefersReducedMotion() || !window.matchMedia("(pointer: fine)").matches) return undefined;
    const bird = q<SVGSVGElement>(cur, ".cursor__bird");
    const ring = q(cur, ".cursor__ring");
    const wing = q(cur, ".cursor-wing");
    const shards = cur.querySelectorAll(".cursor__shard");
    document.documentElement.classList.add("has-bird-cursor");

    const xTo = gsap.quickTo(cur, "x", { duration: 0.32, ease: "power3" });
    const yTo = gsap.quickTo(cur, "y", { duration: 0.32, ease: "power3" });
    const rTo = gsap.quickTo(bird, "rotation", { duration: 0.5, ease: "power2" });
    const flap = gsap.to(wing, { rotation: -22, svgOrigin: WING_ORIGIN, duration: 0.14, yoyo: true, repeat: -1, ease: "sine.inOut", paused: true });
    let lastX = 0;
    let hover: Element | null = null;

    const onMove = (e: MouseEvent) => {
      gsap.set(cur, { opacity: 1 });
      xTo(e.clientX);
      yTo(e.clientY);
      rTo(gsap.utils.clamp(-18, 18, (e.clientX - lastX) * 1.4));
      lastX = e.clientX;
      const hit = e.target instanceof Element ? e.target.closest("a, button, label, input, [data-perch]") : null;
      if (hit !== hover) {
        hover = hit;
        gsap.to(bird, { scale: hit ? 1.3 : 1, duration: 0.3, ease: "back.out(2)" });
        gsap.to(ring, { scale: hit ? 1 : 0, opacity: hit ? 1 : 0, duration: 0.3 });
        if (hit) flap.play();
        else {
          flap.pause();
          gsap.to(wing, { rotation: 0, svgOrigin: WING_ORIGIN, duration: 0.2 });
        }
      }
    };
    const onDown = () => {
      gsap.fromTo(shards, { x: 0, y: 0, opacity: 1, scale: 1, rotation: 0 }, {
        x: (i: number) => Math.cos(i * 1.047) * 30, y: (i: number) => Math.sin(i * 1.047) * 30, rotation: (i: number) => i * 70,
        opacity: 0, scale: 0.3, duration: 0.65, ease: "power3.out",
      });
      gsap.fromTo(bird, { scale: 1.45 }, { scale: hover ? 1.3 : 1, duration: 0.4, ease: "back.out(3)" });
    };
    const onLeave = () => gsap.to(cur, { opacity: 0, duration: 0.2 });

    document.addEventListener("mousemove", onMove);
    document.addEventListener("mousedown", onDown);
    document.documentElement.addEventListener("mouseleave", onLeave);
    return () => {
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mousedown", onDown);
      document.documentElement.removeEventListener("mouseleave", onLeave);
      document.documentElement.classList.remove("has-bird-cursor");
      flap.kill();
    };
  }, []);

  return (
    <div ref={root} className="pointer-events-none fixed top-0 left-0 z-[9999] h-0 w-0 opacity-0" aria-hidden="true">
      <div className="cursor__ring absolute -top-5 -left-5 h-10 w-10 scale-0 rounded-full border-[1.5px] border-peach opacity-0" />
      <svg className="absolute -top-px -left-px overflow-visible" width="2" height="2" viewBox="-1 -1 2 2">
        {["#C0592C", "#F0B987", "#2B7C86", "#C0592C", "#F0B987", "#2B7C86"].map((fill, i) => (
          <polygon key={i} className="cursor__shard" fill={fill} points="0,-4 3.5,3 -3.5,3" opacity="0" />
        ))}
      </svg>
      <svg className="cursor__bird absolute -top-[9px] -left-9 origin-[36px_9px] overflow-visible" viewBox="0 0 770 480" width="38" height="24">
        <BirdParts prefix="cursor" legs={false} outline="#071315" />
      </svg>
    </div>
  );
}

"use client";
import { useEffect, useLayoutEffect, useRef, type DependencyList, type RefObject } from "react";
import { gsap } from "gsap";
import { MotionPathPlugin } from "gsap/MotionPathPlugin";

gsap.registerPlugin(MotionPathPlugin);

const useIsoLayoutEffect = typeof window === "undefined" ? useEffect : useLayoutEffect;

export function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** Runs once the scope element is mounted. `root` is that element. */
export type GsapSetup<T extends Element> = (ctx: gsap.Context, reduce: boolean, root: T) => void;

/**
 * Runs `setup(ctx, reduce, root)` inside a gsap.context scoped to the returned ref, so
 * selector strings only match inside the component, and reverts it on unmount.
 */
export function useGsap<T extends Element = HTMLDivElement>(
  setup: GsapSetup<T>,
  deps: DependencyList = [],
): [RefObject<T | null>, RefObject<gsap.Context | null>] {
  const scope = useRef<T>(null);
  const ctxRef = useRef<gsap.Context>(null);
  useIsoLayoutEffect(() => {
    const root = scope.current;
    if (!root) return undefined;
    const reduce = prefersReducedMotion();
    const ctx = gsap.context((self) => setup(self, reduce, root), root);
    ctxRef.current = ctx;
    return () => ctx.revert();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  return [scope, ctxRef];
}

/** querySelector that throws instead of returning null, for elements a component always renders. */
export function q<E extends Element = Element>(root: ParentNode, selector: string): E {
  const el = root.querySelector<E>(selector);
  if (!el) throw new Error(`missing element: ${selector}`);
  return el;
}

export { gsap };

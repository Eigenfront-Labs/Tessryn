// Bare React Native stress app: draws Tessryn's 12 stress scenes with ordinary Views,
// re-rendered from JavaScript every frame, and prints a report when the suite has
// played once. See benches/comparison/README.md.

import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Image, StatusBar, StyleSheet, View, useWindowDimensions } from "react-native";
import type { ImageSourcePropType, ViewStyle } from "react-native";
import { SCENES, drawScene, emit, makeRecorder, makeTables, position } from "./src/stress";
import type { Affine, Blend, Painter, RGBA } from "./src/stress";

// React Native provides performance.now(); its TypeScript types don't declare it.
declare const performance: { now(): number };

const IMAGES: ImageSourcePropType[] = [
  require("./assets/test-0.png"),
  require("./assets/test-1.png"),
  require("./assets/test-2.png"),
  require("./assets/test-3.png"),
];

const css = (c: RGBA) => `rgba(${Math.round(c[0] * 255)},${Math.round(c[1] * 255)},${Math.round(c[2] * 255)},${c[3]})`;

/** Builds a View tree from the painter calls. */
class ViewPainter implements Painter {
  stack: { children: React.ReactNode[]; wrap: (c: React.ReactNode[]) => React.ReactNode }[] = [];
  key = 0;
  constructor() {
    this.stack.push({ children: [], wrap: (c) => c });
  }
  add(node: React.ReactNode) {
    this.stack[this.stack.length - 1].children.push(node);
  }
  box(x: number, y: number, w: number, h: number, style: ViewStyle) {
    this.add(<View key={this.key++} style={[{ position: "absolute", left: x, top: y, width: w, height: h }, style]} />);
  }
  fill(color: RGBA) {
    this.add(<View key={this.key++} style={[StyleSheet.absoluteFill, { backgroundColor: css(color) }]} />);
  }
  rect(x: number, y: number, w: number, h: number, radius: number, color: RGBA) {
    this.box(x, y, w, h, { borderRadius: radius, backgroundColor: css(color) });
  }
  linear(x: number, y: number, w: number, h: number, radius: number, x0: number, y0: number, x1: number, y1: number, stops: [number, RGBA][]) {
    const deg = (Math.atan2(x1 - x0, -(y1 - y0)) * 180) / Math.PI;
    const list = stops.map(([at, c]) => `${css(c)} ${at * 100}%`).join(", ");
    this.box(x, y, w, h, { borderRadius: radius, backgroundImage: `linear-gradient(${deg}deg, ${list})` } as ViewStyle);
  }
  stroke(x: number, y: number, w: number, h: number, radius: number, width: number, color: RGBA) {
    this.box(x - width / 2, y - width / 2, w + width, h + width, { borderRadius: radius + width / 2, borderWidth: width, borderColor: css(color) });
  }
  image(index: number, x: number, y: number, w: number, h: number) {
    this.add(<Image key={this.key++} source={IMAGES[index]} resizeMode="stretch" style={{ position: "absolute", left: x, top: y, width: w, height: h }} />);
  }
  push(t: Affine | null, clip: [number, number, number, number] | null, opacity: number) {
    const key = this.key++;
    this.stack.push({
      children: [],
      wrap: (children) => {
        let inner: React.ReactNode = children;
        if (clip) {
          const [cx, cy, cw, ch] = clip;
          inner = (
            <View style={{ position: "absolute", left: cx, top: cy, width: cw, height: ch, overflow: "hidden" }}>
              <View style={{ position: "absolute", left: -cx, top: -cy, width: 0, height: 0 }}>{inner}</View>
            </View>
          );
        }
        const style: ViewStyle = t
          ? { position: "absolute", left: 0, top: 0, width: 0, height: 0, transform: [{ matrix: [t.a, t.b, 0, 0, t.c, t.d, 0, 0, 0, 0, 1, 0, t.e, t.f, 0, 1] }] }
          : StyleSheet.absoluteFill;
        return (
          <View key={key} style={[style, opacity < 1 ? { opacity } : null]} needsOffscreenAlphaCompositing={opacity < 1}>
            {inner}
          </View>
        );
      },
    });
  }
  pop() {
    const top = this.stack.pop()!;
    this.add(top.wrap(top.children));
  }
  shadow(x: number, y: number, w: number, h: number, radius: number, blur: number, color: RGBA) {
    this.box(x, y, w, h, { borderRadius: radius, backgroundColor: css(color), boxShadow: `0px 0px ${2 * blur}px ${css(color)}` } as ViewStyle);
    return true;
  }
  star() {
    return false;
  }
  curve() {
    return false;
  }
  pushBlend(mode: Blend) {
    const key = this.key++;
    this.stack.push({
      children: [],
      wrap: (children) => (
        <View key={key} style={[StyleSheet.absoluteFill, { mixBlendMode: mode, isolation: "isolate" } as ViewStyle]}>
          {children}
        </View>
      ),
    });
    return true;
  }
  popBlend() {
    this.pop();
  }
  finish() {
    return this.stack[0].children;
  }
}

export default function App() {
  const { width, height, scale } = useWindowDimensions();
  const tables = useMemo(() => makeTables(), []);
  const recorder = useMemo(() => makeRecorder(), []);
  const [at, setAt] = useState(() => position(0));
  const renderStart = useRef(0);
  const lastWork = useRef(0);
  const lastPartial = useRef(false);
  const shown = useRef(at);
  const done = useRef(false);

  renderStart.current = performance.now();
  const painter = new ViewPainter();
  const full = drawScene(painter, tables, at.index, at.frame, width, height);
  const tree = painter.finish();

  useLayoutEffect(() => {
    // Rendered and committed: what the next frame interval is charged to.
    lastWork.current = performance.now() - renderStart.current;
    lastPartial.current = !full;
    shown.current = at;
  });

  useEffect(() => {
    let last: number | null = null;
    let id = 0;
    const tick = (now: number) => {
      const s = shown.current;
      recorder.record(s.index, s.first, last === null ? null : now - last, lastWork.current, lastPartial.current);
      last = now;
      if (recorder.completed() && !done.current) {
        done.current = true;
        emit(
          {
            framework: "react-native",
            version: require("react-native/package.json").version,
            renderer: "Views (Fabric), re-rendered from JavaScript each frame",
            timing: "requestAnimationFrame intervals on the JavaScript thread; work is render and commit in JavaScript",
            width,
            height,
            scale,
            scenes: recorder.scenes,
          },
          (line) => console.error(line),
        );
      }
      setAt(position(recorder.drawing()));
      id = requestAnimationFrame(tick);
    };
    id = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(id);
  }, [recorder, width, height, scale]);

  return (
    <View style={styles.root}>
      <StatusBar hidden />
      {tree}
    </View>
  );
}

const styles = StyleSheet.create({ root: { flex: 1, backgroundColor: "#181a22", overflow: "hidden" } });

export { SCENES };

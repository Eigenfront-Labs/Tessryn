// Expo stress app: draws Tessryn's 12 stress scenes with react-native-skia, recording
// a Skia picture each frame on Reanimated's UI thread, and prints a report when the
// suite has played once. See benches/comparison/README.md.

import React, { useMemo } from "react";
import { StatusBar, StyleSheet, View, useWindowDimensions } from "react-native";
import {
  BlendMode,
  BlurStyle,
  Canvas,
  ClipOp,
  PaintStyle,
  Picture,
  Skia,
  TileMode,
  createPicture,
  useImage,
} from "@shopify/react-native-skia";
import type { SkCanvas, SkImage } from "@shopify/react-native-skia";
import { useFrameCallback, useSharedValue } from "react-native-reanimated";
import { scheduleOnRN } from "react-native-worklets";
import { PAUSE_MS, SCENES, SCENE_SECONDS, drawScene, emit, makeTables, position } from "./src/stress";
import type { Affine, Blend, Painter, RGBA, SceneRecord } from "./src/stress";

const now = () => {
  "worklet";
  return globalThis.performance ? globalThis.performance.now() : Date.now();
};

/** A Painter over a Skia canvas. Made inside the worklet that records each frame. */
function skiaPainter(canvas: SkCanvas, images: (SkImage | null)[]): Painter {
  "worklet";
  const colour = (c: RGBA) => Skia.Color(Float32Array.of(c[0], c[1], c[2], c[3]));
  const paint = (c: RGBA) => {
    const p = Skia.Paint();
    p.setAntiAlias(true);
    p.setColor(colour(c));
    return p;
  };
  const rrect = (x: number, y: number, w: number, h: number, r: number) => Skia.RRectXY(Skia.XYWHRect(x, y, w, h), r, r);
  const matrix = (t: Affine) => Skia.Matrix([t.a, t.c, t.e, t.b, t.d, t.f, 0, 0, 1]);
  const blends: Record<Blend, BlendMode> = {
    multiply: BlendMode.Multiply,
    screen: BlendMode.Screen,
    overlay: BlendMode.Overlay,
    difference: BlendMode.Difference,
  };
  return {
    fill(c) {
      canvas.drawColor(colour(c));
    },
    rect(x, y, w, h, r, c) {
      canvas.drawRRect(rrect(x, y, w, h, r), paint(c));
    },
    linear(x, y, w, h, r, x0, y0, x1, y1, stops) {
      const p = paint([0, 0, 0, 1]);
      p.setShader(
        Skia.Shader.MakeLinearGradient(
          { x: x0, y: y0 },
          { x: x1, y: y1 },
          stops.map(([, c]) => colour(c)),
          stops.map(([at]) => at),
          TileMode.Clamp,
        ),
      );
      canvas.drawRRect(rrect(x, y, w, h, r), p);
    },
    stroke(x, y, w, h, r, width, c) {
      const p = paint(c);
      p.setStyle(PaintStyle.Stroke);
      p.setStrokeWidth(width);
      canvas.drawRRect(rrect(x, y, w, h, r), p);
    },
    image(index, x, y, w, h) {
      const img = images[index];
      if (!img) return;
      const p = Skia.Paint();
      p.setAntiAlias(true);
      canvas.drawImageRect(img, Skia.XYWHRect(0, 0, img.width(), img.height()), Skia.XYWHRect(x, y, w, h), p);
    },
    push(t, clip, opacity) {
      if (opacity < 1) {
        const p = Skia.Paint();
        p.setAlphaf(opacity);
        canvas.saveLayer(p);
      } else {
        canvas.save();
      }
      if (t) canvas.concat(matrix(t));
      if (clip) canvas.clipRect(Skia.XYWHRect(clip[0], clip[1], clip[2], clip[3]), ClipOp.Intersect, true);
    },
    pop() {
      canvas.restore();
    },
    shadow(x, y, w, h, r, blur, c) {
      const p = paint(c);
      p.setMaskFilter(Skia.MaskFilter.MakeBlur(BlurStyle.Normal, blur, true));
      canvas.drawRRect(rrect(x, y, w, h, r), p);
      return true;
    },
    star(at, points, outer, inner, from, to) {
      // Skia 2 paths are immutable: build them with a PathBuilder.
      const b = Skia.PathBuilder.Make();
      const n = Math.max(points, 2) * 2;
      for (let i = 0; i < n; i++) {
        const rad = i % 2 === 0 ? outer : inner;
        const a = (i / n) * Math.PI * 2 - Math.PI / 2;
        if (i === 0) b.moveTo(Math.cos(a) * rad, Math.sin(a) * rad);
        else b.lineTo(Math.cos(a) * rad, Math.sin(a) * rad);
      }
      const path = b.close().detach();
      const p = paint([0, 0, 0, 1]);
      p.setShader(Skia.Shader.MakeRadialGradient({ x: 0, y: 0 }, outer, [colour(from), colour(to)], null, TileMode.Clamp));
      canvas.save();
      canvas.concat(matrix(at));
      canvas.drawPath(path, p);
      canvas.restore();
      return true;
    },
    curve(p0, p1, p2, p3, width, centre, stops) {
      const path = Skia.PathBuilder.Make().moveTo(p0[0], p0[1]).cubicTo(p1[0], p1[1], p2[0], p2[1], p3[0], p3[1]).detach();
      const p = paint([0, 0, 0, 1]);
      p.setStyle(PaintStyle.Stroke);
      p.setStrokeWidth(width);
      p.setShader(Skia.Shader.MakeSweepGradient(centre[0], centre[1], stops.map(colour), null, TileMode.Clamp, null, 0, 0, 360));
      canvas.drawPath(path, p);
      return true;
    },
    pushBlend(mode) {
      const p = Skia.Paint();
      p.setBlendMode(blends[mode]);
      canvas.saveLayer(p);
      return true;
    },
    popBlend() {
      canvas.restore();
    },
  };
}

type State = { last: number; drawing: number; previous: number | null; done: boolean; scenes: SceneRecord[] };

export default function App() {
  const { width, height, scale } = useWindowDimensions();
  const tables = useMemo(() => makeTables(), []);
  const images = [
    useImage(require("./assets/stress/test-0.png")),
    useImage(require("./assets/stress/test-1.png")),
    useImage(require("./assets/stress/test-2.png")),
    useImage(require("./assets/stress/test-3.png")),
  ];
  const ready = images.every((i) => i !== null);
  const picture = useSharedValue(createPicture(() => {}, { width: 1, height: 1 }));
  const state = useSharedValue<State>({
    last: -1,
    drawing: 0,
    previous: null,
    done: false,
    scenes: SCENES.map((name) => ({ name, available: true, partial: false, intervals: [], work: [], pauses: 0 })),
  });
  const shown = useSharedValue({ index: 0, first: true, work: 0, partial: false });

  const report = (scenes: SceneRecord[]) =>
    emit(
      {
        framework: "expo",
        version: require("expo/package.json").version,
        react_native: require("react-native/package.json").version,
        skia: require("@shopify/react-native-skia/package.json").version,
        renderer: "react-native-skia picture recorded on the UI thread each frame",
        timing: "Reanimated frame callback intervals on the UI thread; work is recording the Skia picture",
        width,
        height,
        scale,
        scenes,
      },
      (line) => console.error(line),
    );

  useFrameCallback((info) => {
    "worklet";
    if (!ready) return;
    const t = info.timestamp;
    const s = shown.value;
    state.modify((st) => {
      "worklet";
      const interval = st.previous === null ? null : t - st.previous;
      st.previous = t;
      const paused = interval !== null && interval - Math.max(s.work, 0) > PAUSE_MS;
      if (interval !== null && !paused) st.drawing += interval / 1000;
      if (!s.first) {
        st.last = -1;
      } else {
        const sc = st.scenes[s.index];
        if (s.partial) sc.partial = true;
        if (paused) sc.pauses++;
        if (st.last === s.index && interval !== null && !paused) sc.intervals.push(Math.round(interval * 1000) / 1000);
        sc.work.push(Math.round(s.work * 1000) / 1000);
        st.last = s.index;
      }
      if (!st.done && st.drawing >= SCENES.length * SCENE_SECONDS) {
        st.done = true;
        scheduleOnRN(report, st.scenes);
      }
      return st;
    }, false);
    const at = position(state.value.drawing);
    const started = now();
    let full = true;
    picture.value = createPicture(
      (canvas) => {
        full = drawScene(skiaPainter(canvas, images), tables, at.index, at.frame, width, height);
      },
      { width, height },
    );
    shown.value = { index: at.index, first: at.first, work: now() - started, partial: !full };
  });

  return (
    <View style={styles.root}>
      <StatusBar hidden />
      <Canvas style={StyleSheet.absoluteFill}>
        <Picture picture={picture} />
      </Canvas>
    </View>
  );
}

const styles = StyleSheet.create({ root: { flex: 1, backgroundColor: "#181a22" } });

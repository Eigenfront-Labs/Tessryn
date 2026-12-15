// Flutter stress app: draws Tessryn's 12 stress scenes (crates/tessryn-spike/src/
// stress.rs and extras.rs) with a CustomPainter, and prints a report when the suite
// has played once. The scenes match benches/comparison/shared/stress.ts. See
// benches/comparison/README.md.

import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import 'core.dart';

export 'core.dart';

Color hue(double h, double a) {
  final c = hueRgb(h);
  return Color.from(alpha: a, red: c[0], green: c[1], blue: c[2]);
}

const background = Color.fromARGB(255, 24, 26, 34);

Float64List affine(double a, double s, double x, double y) {
  final c = math.cos(a) * s, n = math.sin(a) * s;
  return Float64List.fromList([c, n, 0, 0, -n, c, 0, 0, 0, 0, 1, 0, x, y, 0, 1]);
}

/// Draws frame `frame` of scene `index` on `size` (logical pixels).
void drawScene(Canvas canvas, Map<int, Float64List> tables, List<ui.Image> images, int index, int frame, Size size) {
  final w = size.width, h = size.height;
  final name = scenes[index];
  final u = math.max(math.min(w, h), 1.0) / 400;
  final t = frame / 60;
  double r(int seed, int i, int slot) => tables[seed]![i * slots + slot];
  Offset spot(int seed, int i, double? time, double reach) {
    var x = r(seed, i, 10) * w, y = r(seed, i, 11) * h;
    if (time != null) {
      final speed = 0.5 + 2 * r(seed, i, 12);
      final phase = r(seed, i, 13) * tau;
      x += math.sin(time * speed + phase) * reach;
      y += math.cos(time * speed * 0.8 + phase) * reach;
    }
    return Offset(x, y);
  }

  final paint = Paint()..isAntiAlias = true;
  void rect(double x, double y, double rw, double rh, double radius, Color c) {
    paint
      ..color = c
      ..style = PaintingStyle.fill
      ..shader = null;
    canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(x, y, rw, rh), Radius.circular(radius)), paint);
  }

  void shapes(int n, double? time, int seed, int? highlight) {
    for (var i = 0; i < n; i++) {
      final sw = (4 + 20 * r(seed, i, 1)) * u;
      final circle = r(seed, i, 2) < 0.4;
      final sh = circle ? sw : (4 + 20 * r(seed, i, 3)) * u;
      final radius = circle ? sw / 2 : r(seed, i, 4) * math.min(sw, sh) / 2;
      final colour = highlight != null && (i == 7 || i == 8)
          ? hue(highlight / 30 + i * 0.5, 1)
          : hue(r(seed, i, 5), 0.6 + 0.4 * r(seed, i, 6));
      final p = spot(seed, i, time, 30 * u);
      rect(p.dx - sw / 2, p.dy - sh / 2, sw, sh, radius, colour);
    }
  }

  if (name == 'vello-gpu-extras') {
    extras(canvas, tables[11]!, frame, size);
    return;
  }
  if (name == 'change-full-screen') {
    final c = hueRgb(frame / 120);
    canvas.drawColor(
      Color.from(alpha: 1, red: 0.15 + 0.2 * c[0], green: 0.15 + 0.2 * c[1], blue: 0.15 + 0.2 * c[2]),
      BlendMode.src,
    );
  } else {
    canvas.drawColor(background, BlendMode.src);
  }

  switch (name) {
    case 'shapes-500':
      shapes(500, t, 1, null);
    case 'shapes-2000':
      shapes(2000, t, 1, null);
    case 'shapes-5000':
      shapes(5000, t, 1, null);
    case 'change-two-objects':
      shapes(1500, null, 2, frame);
    case 'change-full-screen':
      shapes(1500, null, 2, null);
    case 'change-everything':
      shapes(1500, t, 2, null);
    case 'transparency':
      for (var layer = 0; layer < 6; layer++) {
        canvas.saveLayer(null, Paint()..color = const Color.fromRGBO(0, 0, 0, 0.7));
        for (var half = 0; half < 2; half++) {
          if (half == 1) canvas.saveLayer(null, Paint()..color = const Color.fromRGBO(0, 0, 0, 0.6));
          for (var i = 0; i < 40; i++) {
            final k = layer * 100 + half * 50 + i;
            final sw = (20 + 60 * r(3, k, 1)) * u;
            final p = spot(3, k, t, 40 * u);
            rect(p.dx - sw / 2, p.dy - sw / 2, sw, sw, sw * r(3, k, 2) / 2, hue(r(3, k, 3), 0.3 + 0.2 * r(3, k, 4)));
          }
          if (half == 1) canvas.restore();
        }
        canvas.restore();
      }
    case 'gradients':
      for (var i = 0; i < 300; i++) {
        final gw = (10 + 30 * r(4, i, 1)) * u, gh = (10 + 30 * r(4, i, 2)) * u;
        final p = spot(4, i, null, 0);
        final angle = t * (0.5 + r(4, i, 3)) + r(4, i, 4) * tau;
        final dx = math.cos(angle) * gw / 2, dy = math.sin(angle) * gh / 2;
        final h0 = r(4, i, 5);
        final g = Paint()
          ..isAntiAlias = true
          ..shader = ui.Gradient.linear(
            Offset(p.dx - dx, p.dy - dy),
            Offset(p.dx + dx, p.dy + dy),
            [hue(h0, 1), hue(h0 + 0.33, 0.8), hue(h0 + 0.66, 1)],
            [0, 0.5, 1],
          );
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(p.dx - gw / 2, p.dy - gh / 2, gw, gh),
            Radius.circular(4 * u * r(4, i, 6)),
          ),
          g,
        );
      }
    case 'strokes':
      final s = Paint()
        ..isAntiAlias = true
        ..style = PaintingStyle.stroke;
      for (var i = 0; i < 400; i++) {
        final sw = (8 + 30 * r(5, i, 1)) * u, sh = (8 + 30 * r(5, i, 2)) * u;
        final p = spot(5, i, t, 25 * u);
        s
          ..strokeWidth = (0.5 + 5.5 * r(5, i, 4)) * u
          ..color = hue(r(5, i, 5), 0.7 + 0.3 * r(5, i, 6));
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(p.dx - sw / 2, p.dy - sh / 2, sw, sh),
            Radius.circular(r(5, i, 3) * math.min(sw, sh) / 2),
          ),
          s,
        );
      }
    case 'clip-transform':
      for (var i = 0; i < 40; i++) {
        final p = spot(6, i, null, 0);
        final s = 0.7 + 0.5 * math.sin(t * (0.5 + r(6, i, 1)) + r(6, i, 2) * 6).abs();
        final half = 30 * u;
        canvas.save();
        canvas.transform(affine(t * (0.3 + r(6, i, 3)), s, p.dx, p.dy));
        canvas.clipRect(Rect.fromLTWH(-half, -half, 2 * half, 2 * half));
        for (var k = 0; k < 8; k++) {
          final q = i * 16 + k;
          final sw = (10 + 30 * r(7, q, 1)) * u;
          rect(
            (r(7, q, 2) - 0.5) * 80 * u,
            (r(7, q, 3) - 0.5) * 80 * u,
            sw,
            sw * 0.6,
            r(7, q, 4) * 8 * u,
            hue(r(7, q, 5), 0.85),
          );
        }
        canvas.save();
        canvas.transform(affine(-2 * t, 1, 0, 0));
        canvas.clipRect(Rect.fromLTWH(-half / 2, -half / 2, half, half));
        for (var k = 0; k < 4; k++) {
          final q = i * 16 + k;
          rect(-half, (r(8, q, 1) - 0.5) * half, 2 * half, 6 * u, 0, hue(r(8, q, 2), 1));
        }
        canvas.restore();
        canvas.restore();
      }
    case 'images':
      final ip = Paint()
        ..isAntiAlias = true
        ..filterQuality = FilterQuality.low;
      for (var i = 0; i < 60; i++) {
        final sw = (20 + 50 * r(9, i, 1)) * u;
        final p = spot(9, i, t, 20 * u);
        final img = images[i % 4];
        canvas.save();
        canvas.transform(affine(t * (r(9, i, 2) - 0.5), 1, p.dx, p.dy));
        canvas.drawImageRect(
          img,
          Rect.fromLTWH(0, 0, img.width.toDouble(), img.height.toDouble()),
          Rect.fromLTWH(-sw / 2, -sw / 2, sw, sw * (0.6 + 0.4 * r(9, i, 3))),
          ip,
        );
        canvas.restore();
      }
  }
}

/// The vello_gpu-only scene from extras.rs: shadows, star paths with radial gradients,
/// curves with sweep gradients and blend modes.
void extras(Canvas canvas, Float64List table, int frame, Size size) {
  final w = size.width, h = size.height;
  final u = math.max(math.min(w, h), 1.0) / 400;
  final t = frame / 60;
  double r(int object, int slot) => table[object * slots + slot];
  canvas.drawColor(background, BlendMode.src);
  final shadow = Paint()..color = const Color.fromRGBO(0, 0, 0, 0.45);
  final fill = Paint()..isAntiAlias = true;
  for (var i = 0; i < 24; i++) {
    final cw = (40 + 40 * r(i, 1)) * u, ch = (30 + 30 * r(i, 2)) * u;
    final x = r(i, 3) * (w - cw), y = r(i, 4) * (h - ch);
    final lift = (1 + math.sin(t * (0.5 + r(i, 5)) + r(i, 6) * tau)) * 4 * u;
    shadow.maskFilter = MaskFilter.blur(BlurStyle.normal, 2 + 2 * lift);
    canvas.drawRRect(
      RRect.fromRectAndRadius(Rect.fromLTWH(x + lift, y + 2 * lift, cw, ch), Radius.circular(8 * u)),
      shadow,
    );
    fill.color = hue(r(i, 7), 1);
    canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(x, y, cw, ch), Radius.circular(8 * u)), fill);
  }
  for (var i = 0; i < 40; i++) {
    final o = 100 + i;
    final outer = (10 + 18 * r(o, 1)) * u;
    final points = 5 + i % 4, n = points * 2;
    final path = Path();
    for (var k = 0; k < n; k++) {
      final rad = k.isEven ? outer : outer * 0.45;
      final a = k / n * tau - tau / 4;
      k == 0 ? path.moveTo(math.cos(a) * rad, math.sin(a) * rad) : path.lineTo(math.cos(a) * rad, math.sin(a) * rad);
    }
    path.close();
    canvas.save();
    canvas.transform(affine(t * (r(o, 2) - 0.5) * 2, 1, r(o, 3) * w, r(o, 4) * h));
    canvas.drawPath(
      path,
      Paint()
        ..isAntiAlias = true
        ..shader = ui.Gradient.radial(Offset.zero, outer, [hue(r(o, 5), 1), hue(r(o, 5) + 0.4, 0.6)]),
    );
    canvas.restore();
  }
  for (var i = 0; i < 30; i++) {
    final o = 200 + i;
    Offset p(int slot, double swing) {
      final wobble = math.sin(t * (0.4 + r(o, slot + 10)) + r(o, slot + 20) * tau);
      return Offset(r(o, slot) * w + wobble * swing * u, r(o, slot + 1) * h);
    }

    final a = p(1, 10), b = p(3, 60), c = p(5, 60), d = p(7, 10);
    final path = Path()
      ..moveTo(a.dx, a.dy)
      ..cubicTo(b.dx, b.dy, c.dx, c.dy, d.dx, d.dy);
    final h0 = r(o, 31);
    canvas.drawPath(
      path,
      Paint()
        ..isAntiAlias = true
        ..style = PaintingStyle.stroke
        ..strokeWidth = (1 + 5 * r(o, 30)) * u
        ..shader = ui.Gradient.sweep(
          p(3, 0),
          [hue(h0, 1), hue(h0 + 0.5, 1), hue(h0, 1)],
          const [0.0, 0.5, 1.0],
          TileMode.clamp,
          0,
          tau,
        ),
    );
  }
  const blends = [BlendMode.multiply, BlendMode.screen, BlendMode.overlay, BlendMode.difference];
  for (var g = 0; g < 4; g++) {
    final cx = w * (g + 0.5) / 4, cy = h * 0.82;
    canvas.saveLayer(null, Paint()..blendMode = blends[g]);
    for (var k = 0; k < 3; k++) {
      final a = k / 3 * tau + t;
      fill.color = hue(k / 3, 0.85);
      canvas.drawCircle(Offset(cx + math.cos(a) * 14 * u, cy + math.sin(a) * 14 * u), 22 * u, fill);
    }
    canvas.restore();
  }
}

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
  runApp(const StressApp());
}

class StressApp extends StatelessWidget {
  const StressApp({super.key});
  @override
  Widget build(BuildContext context) => const MaterialApp(
    debugShowCheckedModeBanner: false,
    home: Scaffold(backgroundColor: background, body: StressView()),
  );
}

class StressView extends StatefulWidget {
  const StressView({super.key});
  @override
  State<StressView> createState() => StressViewState();
}

class StressViewState extends State<StressView> with SingleTickerProviderStateMixin {
  final tables = makeTables();
  final recorder = Recorder();
  // Ticks every frame, so every frame repaints, as Tessryn's does, even when the
  // scene's 60 Hz frame number hasn't changed.
  final repaint = ValueNotifier(0);
  var at = position(0);
  List<ui.Image>? images;
  late final Ticker ticker;
  Duration? last;
  var shownWork = 0.0;
  var shown = position(0);
  var done = false;

  @override
  void initState() {
    super.initState();
    _load();
    ticker = createTicker(_tick)..start();
  }

  Future<void> _load() async {
    final loaded = <ui.Image>[];
    for (var i = 0; i < 4; i++) {
      final data = await rootBundle.load('assets/test-$i.png');
      final codec = await ui.instantiateImageCodec(data.buffer.asUint8List());
      loaded.add((await codec.getNextFrame()).image);
    }
    setState(() => images = loaded);
  }

  void _tick(Duration elapsed) {
    if (images == null) return;
    final interval = last == null ? null : (elapsed - last!).inMicroseconds / 1000;
    last = elapsed;
    recorder.record(shown.index, shown.first, interval, shownWork);
    if (recorder.completed && !done) {
      done = true;
      _report();
    }
    at = position(recorder.drawing);
    repaint.value++;
  }

  void _report() {
    final view = View.of(context);
    final size = view.physicalSize / view.devicePixelRatio;
    final text = jsonEncode({
      'framework': 'flutter',
      'version': FlutterVersion.version ?? 'unknown',
      'renderer': 'CustomPainter (Impeller on iOS and Android, Skia on macOS unless Impeller is enabled)',
      'timing': 'Ticker intervals on the UI thread; work is recording the picture in paint()',
      'width': size.width,
      'height': size.height,
      'scale': view.devicePixelRatio,
      'scenes': [for (final s in recorder.records) s.toJson()],
    });
    final id = DateTime.now().microsecondsSinceEpoch.toRadixString(36);
    const chunk = 800;
    final parts = (text.length / chunk).ceil();
    for (var i = 0; i < parts; i++) {
      // ignore: avoid_print
      print('TSTRESS $id ${i + 1}/$parts ${text.substring(i * chunk, math.min(text.length, (i + 1) * chunk))}');
    }
  }

  @override
  void dispose() {
    ticker.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final imgs = images;
    if (imgs == null) return const SizedBox.expand();
    return SizedBox.expand(child: CustomPaint(painter: ScenePainter(this, imgs)));
  }
}

class ScenePainter extends CustomPainter {
  ScenePainter(this.state, this.images) : super(repaint: state.repaint);
  final StressViewState state;
  final List<ui.Image> images;

  @override
  void paint(Canvas canvas, Size size) {
    final at = state.at;
    final started = Stopwatch()..start();
    try {
      drawScene(canvas, state.tables, images, at.index, at.frame, size);
    } catch (e) {
      // Charge the frame to the right scene and report the error, rather than
      // leaving the last scene's frames running on.
      state.recorder.records[at.index].errors.add(e.toString());
    }
    state.shownWork = started.elapsedMicroseconds / 1000;
    state.shown = at;
  }

  @override
  bool shouldRepaint(ScenePainter old) => true;
}

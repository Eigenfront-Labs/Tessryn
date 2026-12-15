// The pure parts of the Flutter stress app: the scene list, seeded numbers, hues,
// the suite clock and the frame recorder. No Flutter imports, so `dart test` can
// check them. They match benches/comparison/shared/stress.ts.

import 'dart:math' as math;
import 'dart:typed_data';

const scenes = [
  'shapes-500',
  'shapes-2000',
  'shapes-5000',
  'transparency',
  'gradients',
  'strokes',
  'clip-transform',
  'images',
  'change-two-objects',
  'change-full-screen',
  'change-everything',
  'vello-gpu-extras',
];
const sceneSeconds = 3.0;
const pauseMs = 2000.0;
const slots = 32;
const tau = math.pi * 2;

int _mix(int x) {
  var z = x + 0x9E3779B97F4A7C15;
  z = (z ^ (z >>> 30)) * 0xBF58476D1CE4E5B9;
  z = (z ^ (z >>> 27)) * 0x94D049BB133111EB;
  return z ^ (z >>> 31);
}

/// `unit(seed, object, slot)` from stress.rs: a number in 0..1, the same every run.
double unit(int seed, int object, int slot) => (_mix(seed ^ _mix(object ^ _mix(slot))) >>> 40) / (1 << 24);

/// Seeded numbers per seed, `slots` per object, as in shared/stress.ts.
Map<int, Float64List> makeTables() {
  const plan = <List<Object>>[
    [
      1,
      5000,
      [1, 2, 3, 4, 5, 6, 10, 11, 12, 13],
    ],
    [
      2,
      1500,
      [1, 2, 3, 4, 5, 6, 10, 11, 12, 13],
    ],
    [
      3,
      590,
      [1, 2, 3, 4, 10, 11, 12, 13],
    ],
    [
      4,
      300,
      [1, 2, 3, 4, 5, 6, 10, 11],
    ],
    [
      5,
      400,
      [1, 2, 3, 4, 5, 6, 10, 11, 12, 13],
    ],
    [
      6,
      40,
      [1, 2, 3, 10, 11],
    ],
    [
      7,
      648,
      [1, 2, 3, 4, 5],
    ],
    [
      8,
      648,
      [1, 2],
    ],
    [
      9,
      60,
      [1, 2, 3, 10, 11, 12, 13],
    ],
  ];
  final tables = <int, Float64List>{};
  for (final p in plan) {
    final seed = p[0] as int, objects = p[1] as int;
    final t = Float64List(objects * slots);
    for (var o = 0; o < objects; o++) {
      for (final s in p[2] as List<int>) {
        t[o * slots + s] = unit(seed, o, s);
      }
    }
    tables[seed] = t;
  }
  final extras = Float64List(230 * slots);
  for (var o = 0; o < 230; o++) {
    for (var s = 0; s < slots; s++) {
      extras[o * slots + s] = unit(11, o, s);
    }
  }
  tables[11] = extras;
  return tables;
}

List<double> hueRgb(double h) {
  final x = math.max((h - h.truncate()) * 6, 0.0);
  double f(double o) {
    final k = (x + o) % 6;
    return (1 - math.min(k, 4 - k).clamp(0.0, 1.0)).clamp(0.0, 1.0);
  }

  return [f(5), f(3), f(1)];
}

/// Where the run is: scene, frame number and whether it's the measured first pass.
({int index, int frame, bool first}) position(double elapsed) {
  final total = scenes.length * sceneSeconds;
  final e = elapsed.isFinite ? math.max(elapsed, 0.0) : 0.0;
  final within = e % total;
  final index = math.min((within / sceneSeconds).floor(), scenes.length - 1);
  return (index: index, frame: ((within - index * sceneSeconds) * 60).floor(), first: e < total);
}

/// What the app measured for one scene on the first pass.
class SceneRecord {
  SceneRecord(this.name);
  final String name;
  final intervals = <double>[];
  final work = <double>[];
  var pauses = 0;
  final errors = <String>{};
  Map<String, Object> toJson() => {
    'name': name,
    'available': true,
    'partial': false,
    'intervals': intervals,
    'work': work,
    'pauses': pauses,
    'errors': errors.toList(),
  };
}

/// Records frames the way tessryn-spike's Playback does (see shared/stress.ts).
class Recorder {
  final records = [for (final s in scenes) SceneRecord(s)];
  var _last = -1;
  var drawing = 0.0;
  void record(int index, bool first, double? intervalMs, double workMs) {
    final paused = intervalMs != null && intervalMs - math.max(workMs, 0) > pauseMs;
    if (intervalMs != null && !paused) drawing += intervalMs / 1000;
    if (!first) {
      _last = -1;
      return;
    }
    final s = records[index];
    if (paused) s.pauses++;
    if (_last == index && intervalMs != null && !paused) s.intervals.add((intervalMs * 1000).round() / 1000);
    s.work.add((workMs * 1000).round() / 1000);
    _last = index;
  }

  bool get completed => drawing >= scenes.length * sceneSeconds;
}

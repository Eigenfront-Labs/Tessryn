import 'package:test/test.dart';
import 'package:tessryn_compare/core.dart';

void main() {
  test('seeded numbers match the JavaScript port and Rust', () {
    // From shared/stress.ts's unit(), which uses BigInt like Rust's u64 maths.
    expect(unit(1, 0, 1), 0.42321139574050903);
    expect(unit(2, 7, 5), 0.49615252017974854);
    expect(unit(11, 229, 31), 0.18597626686096191);
    expect(unit(3, 589, 13), 0.8530320525169373);
  });

  test('the suite plays each scene for three seconds of drawing', () {
    expect(position(0), (index: 0, frame: 0, first: true));
    expect(position(3.5), (index: 1, frame: 30, first: true));
    expect(position(35.99).index, 11);
    expect(position(36.5), (index: 0, frame: 30, first: false));
  });

  test('pauses are idle time, not slow frames', () {
    final r = Recorder();
    r.record(0, true, null, 1);
    r.record(0, true, 16, 1);
    r.record(0, true, 2500, 2400);
    r.record(0, true, 2101, 1);
    expect(r.records[0].intervals, [16, 2500]);
    expect(r.records[0].pauses, 1);
    expect(r.drawing, closeTo(2.516, 1e-9));
  });

  test('hues cover the wheel', () {
    expect(hueRgb(0), [1, 0, 0]);
    expect(hueRgb(1 / 3), [0, 1, 0]);
    expect(hueRgb(2 / 3), [0, 0, 1]);
  });
}

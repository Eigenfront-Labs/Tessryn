use crate::report::*;

#[test]
fn percentiles_use_the_nearest_rank() {
    let v: Vec<f64> = (1..=100).map(f64::from).collect();
    assert_eq!(percentile(&v, 50.0), Some(50.0));
    assert_eq!(percentile(&v, 95.0), Some(95.0));
    assert_eq!(percentile(&v, 99.0), Some(99.0));
    assert_eq!(percentile(&v, 100.0), Some(100.0));
    assert_eq!(percentile(&v, 0.0), Some(1.0), "the lowest rank is 1");
    assert_eq!(percentile(&[7.0], 99.0), Some(7.0));
    assert_eq!(percentile(&[], 50.0), None);
}

#[test]
fn frames_count_every_present_but_only_real_intervals() {
    let mut t = FrameTimes::default();
    t.record(None);
    for ms in [16.0, 17.0, f64::NAN, -1.0, 33.0] {
        t.record(Some(ms));
    }
    let s = t.summary();
    assert_eq!(
        (s.frames, s.intervals),
        (6, 3),
        "NaN and negative intervals are dropped"
    );
    assert_eq!((s.p50_ms, s.max_ms), (Some(17.0), Some(33.0)));
    assert_eq!(t.frames(), 6);

    let empty = FrameTimes::default().summary();
    assert_eq!((empty.frames, empty.p95_ms, empty.max_ms), (0, None, None));
}

#[test]
fn only_the_newest_intervals_are_kept() {
    let mut t = FrameTimes::default();
    t.record(Some(1000.0));
    for _ in 0..MAX_INTERVALS {
        t.record(Some(1.0));
    }
    let s = t.summary();
    assert_eq!(s.intervals, MAX_INTERVALS);
    assert_eq!(s.max_ms, Some(1.0), "the oldest interval was dropped");
    assert_eq!(s.frames, MAX_INTERVALS as u64 + 1);
}

#[test]
fn the_report_serializes_with_its_version_and_platform() {
    let report = Report {
        report_version: REPORT_VERSION,
        platform: platform(),
        elapsed_s: 1.5,
        adapter: None,
        surface: None,
        lifecycle: Lifecycle {
            resumed: 1,
            ..Lifecycle::default()
        },
        frames: FrameTimes::default().summary(),
        correctness: None,
        errors: vec!["boom".into()],
    };
    let json: serde_json::Value = serde_json::to_value(&report).unwrap();
    assert_eq!(json["report_version"], "0.1");
    assert_eq!(json["lifecycle"]["resumed"], 1);
    assert_eq!(json["errors"][0], "boom");
    assert_eq!(json["platform"], platform());
    if cfg!(target_os = "macos") {
        assert_eq!(platform(), "macos");
    }
    assert!(["macos", "ios", "android", "other"].contains(&platform()));
}

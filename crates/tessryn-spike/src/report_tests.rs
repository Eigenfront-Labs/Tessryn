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
        renderers: vec![RendererReport::new("vello")],
        stress: None,
        errors: vec!["boom".into()],
    };
    let json: serde_json::Value = serde_json::to_value(&report).unwrap();
    assert_eq!(json["report_version"], "0.3");
    assert!(json["stress"].is_null());
    let r = &json["renderers"][0];
    assert_eq!(
        (&r["name"], &r["available"]),
        (&"vello".into(), &false.into())
    );
    assert_eq!(r["frames"]["frames"], 0);
    assert!(r["golden"].is_null() && r["offscreen"].as_array().unwrap().is_empty());
    assert_eq!(json["lifecycle"]["resumed"], 1);
    assert_eq!(json["errors"][0], "boom");
    assert_eq!(json["platform"], platform());
    if cfg!(target_os = "macos") {
        assert_eq!(platform(), "macos");
    }
    assert!(["macos", "ios", "android", "other"].contains(&platform()));
}

#[test]
fn work_summaries_use_nearest_rank() {
    let w = work_summary(&[4.0, 1.0, 3.0, 2.0]);
    assert_eq!(w.samples, 4);
    assert_eq!(
        (w.p50_ms, w.p95_ms, w.max_ms),
        (Some(2.0), Some(4.0), Some(4.0))
    );
    let e = work_summary(&[]);
    assert_eq!((e.samples, e.p50_ms, e.max_ms), (0, None, None));
}

#[test]
fn stress_reports_serialize_every_scene() {
    let scene = SceneReport {
        name: "shapes-500",
        available: true,
        frames: FrameTimes::default().summary(),
        fps: Some(60.0),
        dropped: 2,
        work: work_summary(&[1.0]),
        redrawn: Some(0.25),
        pauses: 1,
        offscreen: None,
        correctness: None,
        errors: vec![],
    };
    let r = StressReport {
        renderer: "cpu",
        scene_seconds: 3.0,
        refresh_hz: Some(120.0),
        scale: 2.0,
        width: 800,
        height: 600,
        check_size: (512, 1024),
        completed: true,
        scenes: vec![scene],
    };
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["renderer"], "cpu");
    assert_eq!(json["completed"], true);
    assert_eq!(json["check_size"][1], 1024);
    let s = &json["scenes"][0];
    assert_eq!(
        (&s["name"], &s["dropped"], &s["redrawn"]),
        (&"shapes-500".into(), &2.into(), &0.25.into())
    );
    assert_eq!(s["work"]["p50_ms"], 1.0);
    assert_eq!(s["pauses"], 1);
    assert!(s["offscreen"].is_null());
}

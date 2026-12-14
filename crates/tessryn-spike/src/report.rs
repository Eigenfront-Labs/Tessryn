//! What a spike run measured, written as JSON. Pure: no GPU or window types.

use serde::Serialize;

/// The report format's version.
pub const REPORT_VERSION: &str = "0.1";

/// How many frame intervals are kept; older ones are dropped first.
pub const MAX_INTERVALS: usize = 10_000;

/// The time between consecutive presented frames, in milliseconds.
#[derive(Debug, Clone, Default)]
pub struct FrameTimes {
    intervals: Vec<f64>,
    frames: u64,
}

impl FrameTimes {
    /// Records one presented frame, `interval_ms` after the previous one (`None` for
    /// the first frame after a start or a resume).
    pub fn record(&mut self, interval_ms: Option<f64>) {
        self.frames += 1;
        if let Some(ms) = interval_ms.filter(|ms| ms.is_finite() && *ms >= 0.0) {
            if self.intervals.len() == MAX_INTERVALS {
                self.intervals.remove(0);
            }
            self.intervals.push(ms);
        }
    }

    /// Frames presented so far.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The summary of the kept intervals.
    pub fn summary(&self) -> FrameSummary {
        let mut sorted = self.intervals.clone();
        sorted.sort_by(f64::total_cmp);
        FrameSummary {
            frames: self.frames,
            intervals: sorted.len(),
            p50_ms: percentile(&sorted, 50.0),
            p95_ms: percentile(&sorted, 95.0),
            p99_ms: percentile(&sorted, 99.0),
            max_ms: sorted.last().copied(),
        }
    }
}

/// The nearest-rank percentile of sorted values, or `None` when there are none.
pub fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (p / 100.0 * sorted.len() as f64).ceil() as usize;
    Some(sorted[rank.clamp(1, sorted.len()) - 1])
}

/// Frame timing, from the CPU side: the time between presents.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrameSummary {
    /// Frames presented.
    pub frames: u64,
    /// Intervals measured (frames after a start or resume have none).
    pub intervals: usize,
    /// Median interval.
    pub p50_ms: Option<f64>,
    /// 95th percentile interval.
    pub p95_ms: Option<f64>,
    /// 99th percentile interval.
    pub p99_ms: Option<f64>,
    /// Longest interval.
    pub max_ms: Option<f64>,
}

/// Lifecycle events the host delivered.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Lifecycle {
    /// The app was resumed (including the first start).
    pub resumed: u32,
    /// The app was suspended, and its surface dropped.
    pub suspended: u32,
    /// The window changed size.
    pub resized: u32,
    /// Surfaces created: one per resume, plus any recreated after a loss.
    pub surfaces_created: u32,
    /// Frames skipped because the surface was outdated, lost, occluded or timed out.
    pub frames_skipped: u32,
}

/// The GPU adapter wgpu chose.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AdapterReport {
    /// Adapter name.
    pub name: String,
    /// Backend: Vulkan, Metal, Gl and so on.
    pub backend: String,
    /// Integrated, discrete, virtual or CPU.
    pub device_type: String,
    /// Driver name and version, when the backend reports them.
    pub driver: String,
}

/// The surface as configured last.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SurfaceReport {
    /// Texture format.
    pub format: String,
    /// Present mode.
    pub present_mode: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// The GPU drawing of the golden scene compared with the CPU reference renderer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Correctness {
    /// Golden scene size in pixels.
    pub width: u32,
    /// Golden scene size in pixels.
    pub height: u32,
    /// Largest per-channel difference, premultiplied, in 0..=1.
    pub max_difference: f32,
    /// The allowed difference.
    pub tolerance: f32,
    /// Whether the difference is within the tolerance.
    pub pass: bool,
}

/// One spike run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// [`REPORT_VERSION`].
    pub report_version: &'static str,
    /// `macos`, `ios` or `android`, from the build target.
    pub platform: &'static str,
    /// Seconds since the app started.
    pub elapsed_s: f64,
    /// The adapter, once one was chosen.
    pub adapter: Option<AdapterReport>,
    /// The surface, once one was configured.
    pub surface: Option<SurfaceReport>,
    /// Lifecycle events.
    pub lifecycle: Lifecycle,
    /// Frame timing.
    pub frames: FrameSummary,
    /// The golden scene check, once it ran.
    pub correctness: Option<Correctness>,
    /// Errors, in the order they happened.
    pub errors: Vec<String>,
}

/// The platform this was built for.
pub fn platform() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "other"
    }
}

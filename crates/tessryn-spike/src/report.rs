//! What a spike run measured, written as JSON. Pure: no GPU or window types.

use serde::Serialize;

/// The report format's version.
pub const REPORT_VERSION: &str = "0.3";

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

    /// The recorded intervals between frames, in milliseconds.
    pub fn intervals(&self) -> &[f64] {
        &self.intervals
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

/// A renderer's drawing of the feature scene compared with the CPU reference renderer.
/// Edge pixels differ by anti-aliasing method, so it counts pixels over the tolerance.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeatureCheck {
    /// Size drawn, in pixels.
    pub width: u32,
    /// Size drawn, in pixels.
    pub height: u32,
    /// Largest per-channel difference, in 0..=1.
    pub max_difference: f32,
    /// Mean per-channel difference, in 0..=1.
    pub mean_difference: f32,
    /// Pixels with any channel further off than `tolerance`.
    pub pixels_over_tolerance: u64,
    /// Of those, pixels away from any edge in the reference drawing (all eight
    /// neighbours match it): differences there are not anti-aliasing.
    pub interior_pixels_over_tolerance: u64,
    /// Largest per-channel difference away from edges.
    pub interior_max_difference: f32,
    /// Pixels compared.
    pub pixels: u64,
    /// The golden scene's tolerance, used for the count.
    pub tolerance: f32,
}

/// How long a renderer took to draw a scene offscreen and finish, per run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Timing {
    /// Which scene: `frame` (the window's rectangles) or `features`.
    pub scene: &'static str,
    /// Size drawn, in pixels.
    pub width: u32,
    /// Size drawn, in pixels.
    pub height: u32,
    /// Runs measured.
    pub runs: usize,
    /// Median run.
    pub p50_ms: Option<f64>,
    /// 95th percentile run.
    pub p95_ms: Option<f64>,
    /// Longest run.
    pub max_ms: Option<f64>,
}

/// What one renderer did in this run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RendererReport {
    /// `rects` or `vello`.
    pub name: &'static str,
    /// Whether it could be set up on this device.
    pub available: bool,
    /// The golden scene check.
    pub golden: Option<Correctness>,
    /// The feature scene check, when it can draw that scene.
    pub features: Option<FeatureCheck>,
    /// Why it can't draw the feature scene, when it can't.
    pub unsupported: Option<String>,
    /// Offscreen draw times.
    pub offscreen: Vec<Timing>,
    /// The frames it presented in the window.
    pub frames: FrameSummary,
    /// Its errors, in the order they happened.
    pub errors: Vec<String>,
}

impl RendererReport {
    /// An empty report for `name`.
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            available: false,
            golden: None,
            features: None,
            unsupported: None,
            offscreen: Vec::new(),
            frames: FrameTimes::default().summary(),
            errors: Vec::new(),
        }
    }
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
    /// Each renderer compared for ADR-0005.
    pub renderers: Vec<RendererReport>,
    /// The hard-core stress run, when this run was one (`--stress`).
    pub stress: Option<StressReport>,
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

/// CPU time a renderer spent per window frame: building the scene, translating or
/// rasterizing it, and uploading. GPU time isn't in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkSummary {
    /// Frames measured.
    pub samples: usize,
    /// Median.
    pub p50_ms: Option<f64>,
    /// 95th percentile.
    pub p95_ms: Option<f64>,
    /// Longest.
    pub max_ms: Option<f64>,
}

/// The summary of per-frame CPU times in milliseconds.
pub fn work_summary(samples: &[f64]) -> WorkSummary {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    WorkSummary {
        samples: sorted.len(),
        p50_ms: percentile(&sorted, 50.0),
        p95_ms: percentile(&sorted, 95.0),
        max_ms: sorted.last().copied(),
    }
}

/// One stress scene in a stress run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SceneReport {
    /// The scene's name, such as `shapes-2000`.
    pub name: &'static str,
    /// Whether this renderer can draw it.
    pub available: bool,
    /// Window frames while it played, the first time through the suite.
    pub frames: FrameSummary,
    /// Frames presented a second while it played.
    pub fps: Option<f64>,
    /// Intervals longer than 1.5 display refreshes: frames the display showed twice.
    pub dropped: usize,
    /// CPU time per window frame.
    pub work: WorkSummary,
    /// The mean share of the window redrawn per frame, 0 to 1.
    pub redrawn: Option<f64>,
    /// Gaps between frames over two seconds: the platform held the window back. They
    /// aren't counted as frame times.
    pub pauses: usize,
    /// Drawing one full frame offscreen at the window's size, until the GPU finished.
    pub offscreen: Option<Timing>,
    /// The renderer's pixels compared with Tessryn's CPU reference renderer.
    pub correctness: Option<FeatureCheck>,
    /// Its errors.
    pub errors: Vec<String>,
}

/// The hard-core renderer test (ADR-0005): one renderer through every stress scene.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StressReport {
    /// `cpu` or `vello_gpu`.
    pub renderer: &'static str,
    /// How long each scene plays in the window.
    pub scene_seconds: f64,
    /// The display's refresh rate, when the platform reports it.
    pub refresh_hz: Option<f64>,
    /// Pixels per logical unit.
    pub scale: f64,
    /// The window's width in pixels when the suite started.
    pub width: u32,
    /// The window's height in pixels when the suite started.
    pub height: u32,
    /// The size the scenes were compared at, in pixels.
    pub check_size: (u32, u32),
    /// Whether every scene has played once in the window.
    pub completed: bool,
    /// Every scene, in the order the suite plays them.
    pub scenes: Vec<SceneReport>,
}

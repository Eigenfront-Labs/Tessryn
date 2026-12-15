//! The window side of the spike: lifecycle, surface, frame loop and the report.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use tessryn_scene::{ImageStore, ReferenceRenderer};

use crate::cpu_gpu::CpuPresenter;
use crate::features::{self, FEATURE_SIZE, Renderer};
use crate::golden::{self, RectInstance};
use crate::gpu::{Gpu, Output, Target};
use crate::report::{
    Correctness, FrameTimes, Lifecycle, REPORT_VERSION, RendererReport, Report, StressReport,
    SurfaceReport, platform,
};
use crate::stress::{self, Playback, Position, SceneChecks, Stress, Suite};
use crate::strips::{self, Encoded};
use crate::strips_gpu::StripsGpu;
use crate::vello_gpu::VelloGpu;
use crate::vello_scene;

/// The offscreen size the renderers are timed at.
const BENCH_SIZE: (u32, u32) = (1024, 1024);
/// Timed runs per scene, unless the budget runs out first.
const BENCH_RUNS: usize = 30;
/// The most time spent timing one scene on one renderer.
const BENCH_BUDGET: Duration = Duration::from_secs(3);
/// Timed runs per stress scene offscreen, unless the budget runs out first.
const STRESS_RUNS: usize = 20;
/// The most time spent timing one stress scene offscreen.
const STRESS_BUDGET: Duration = Duration::from_millis(1500);
/// The size stress scenes are compared with the CPU reference at, in pixels.
const CHECK_SIZE: (u32, u32) = (512, 1024);
/// The frame of each stress scene that is compared and pictured.
const CHECK_FRAME: u64 = 30;
/// The window's background, ink.
const INK: [f32; 4] = [0.078, 0.094, 0.157, 1.0];

/// How a run behaves.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Where to write the report, rewritten about once a second and on every
    /// lifecycle event. `None` writes nothing.
    pub report_path: Option<PathBuf>,
    /// Quit after this long. `None` runs until the host closes the app.
    pub run_for: Option<Duration>,
    /// Ask for a new window size once after this long (desktop only), to exercise
    /// resizing without a person.
    pub resize_after: Option<Duration>,
    /// The renderer this run checks, times and draws every window frame with.
    pub renderer: Renderer,
    /// Play the hard-core stress scenes instead of the plain frame (ADR-0005).
    pub stress: bool,
    /// Where to write a BMP picture of each stress scene, when set.
    pub snapshots: Option<PathBuf>,
}

/// A stress run's state.
struct StressRun {
    suite: Suite,
    playback: Playback,
    checks: Vec<SceneChecks>,
    cpu: CpuPresenter,
    scale: f64,
    size: (u32, u32),
    refresh_hz: Option<f64>,
    /// Seconds of drawing so far: the suite's clock. It only moves while frames are
    /// presented, so a scene still gets its full time if the platform holds frames
    /// back (a window not yet shown, a pause).
    drawing_s: f64,
}

/// Runs the spike on `event_loop` until it quits.
pub fn run(event_loop: EventLoop<()>, options: Options) -> Result<(), String> {
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(options);
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("the event loop failed: {e}"))?;
    app.write_report();
    Ok(())
}

struct Surface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

struct App {
    options: Options,
    started: Instant,
    /// When the window started drawing, after the offscreen checks: the run length and
    /// the resize are timed from here.
    clock: Instant,
    instance: wgpu::Instance,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    target: Option<Target>,
    surface: Option<Surface>,
    surface_report: Option<SurfaceReport>,
    lifecycle: Lifecycle,
    times: FrameTimes,
    last_present: Option<Instant>,
    correctness: Option<Correctness>,
    errors: Vec<String>,
    last_write: Instant,
    resize_requested: bool,
    vello: Option<VelloGpu>,
    strips: Option<StripsGpu>,
    /// The chosen renderer's checks, timings and errors.
    chosen: RendererReport,
    /// Window frames the chosen renderer drew.
    chosen_times: FrameTimes,
    first_frame_drawn: bool,
    stress: Option<StressRun>,
}

impl App {
    fn new(options: Options) -> Self {
        let now = Instant::now();
        Self {
            options: options.clone(),
            started: now,
            clock: now,
            instance: wgpu::Instance::new(instance_descriptor()),
            window: None,
            gpu: None,
            target: None,
            surface: None,
            surface_report: None,
            lifecycle: Lifecycle::default(),
            times: FrameTimes::default(),
            last_present: None,
            correctness: None,
            errors: Vec::new(),
            last_write: now,
            resize_requested: false,
            vello: None,
            strips: None,
            chosen: RendererReport::new(options.renderer.name()),
            chosen_times: FrameTimes::default(),
            first_frame_drawn: false,
            stress: None,
        }
    }

    fn report(&self) -> Report {
        Report {
            report_version: REPORT_VERSION,
            platform: platform(),
            elapsed_s: self.started.elapsed().as_secs_f64(),
            adapter: self.gpu.as_ref().map(Gpu::adapter_report),
            surface: self.surface_report.clone(),
            lifecycle: self.lifecycle.clone(),
            frames: self.times.summary(),
            correctness: self.correctness.clone(),
            renderers: vec![RendererReport {
                frames: self.chosen_times.summary(),
                ..self.chosen.clone()
            }],
            stress: self.stress.as_ref().map(|r| StressReport {
                renderer: self.options.renderer.name(),
                scene_seconds: stress::SCENE_SECONDS,
                refresh_hz: r.refresh_hz,
                scale: r.scale,
                width: r.size.0,
                height: r.size.1,
                check_size: CHECK_SIZE,
                completed: r.playback.completed(r.drawing_s),
                scenes: r.playback.reports(r.refresh_hz.unwrap_or(60.0), &r.checks),
            }),
            errors: self.errors.clone(),
        }
    }

    fn write_report(&mut self) {
        self.last_write = Instant::now();
        let Some(path) = &self.options.report_path else {
            return;
        };
        let json = serde_json::to_string_pretty(&self.report()).expect("the report serializes");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(path, json) {
            self.errors.push(format!(
                "couldn't write the report to {}: {e}",
                path.display()
            ));
        }
    }

    fn error(&mut self, message: String) {
        eprintln!("tessryn-spike: {message}");
        self.errors.push(message);
        self.write_report();
    }

    /// Creates the surface for the window, and the device on first use.
    fn create_surface(&mut self, window: Arc<Window>) {
        let surface = match self.instance.create_surface(window.clone()) {
            Ok(s) => s,
            Err(e) => return self.error(format!("couldn't create a surface: {e}")),
        };
        if self.gpu.is_none() {
            match pollster::block_on(Gpu::new(&self.instance, &surface)) {
                Ok(mut gpu) => {
                    match gpu.check_golden() {
                        Ok(c) => self.correctness = Some(c),
                        Err(e) => self.errors.push(format!("golden scene check failed: {e}")),
                    }
                    self.target = Some(gpu.target());
                    self.gpu = Some(gpu);
                    if self.options.stress {
                        self.check_stress(&window);
                    } else {
                        match self.options.renderer {
                            Renderer::Rects => self.check_rects(),
                            Renderer::Vello => self.check_vello(),
                            Renderer::VelloGpu => self.check_strips(),
                            Renderer::Cpu => {
                                self.chosen.available = true;
                                self.chosen.unsupported =
                                    Some("the cpu renderer only runs the stress scenes".into());
                            }
                        }
                    }
                }
                Err(e) => return self.error(e),
            }
        }
        let gpu = self.gpu.as_ref().expect("created above");
        let caps = surface.get_capabilities(&gpu.adapter);
        // A non-sRGB format, so colours match the CPU reference renderer.
        let Some(format) = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.remove_srgb_suffix() == *f)
            .or_else(|| caps.formats.first().copied())
        else {
            return self.error("the surface offers no texture format".into());
        };
        if let Some(s) = &mut self.strips {
            s.prepare(&gpu.device, &gpu.queue, format);
        }
        if !self.first_frame_drawn {
            // The window run starts now, after the offscreen checks and set-up.
            self.clock = Instant::now();
        }
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&gpu.device, &config);
        self.lifecycle.surfaces_created += 1;
        self.surface = Some(Surface { surface, config });
        self.note_surface();
    }

    /// Checks and times the rectangle path offscreen, once.
    fn check_rects(&mut self) {
        let Self {
            gpu: Some(gpu),
            target: Some(target),
            correctness,
            chosen: rects,
            ..
        } = self
        else {
            return;
        };
        let (scene, _) = features::feature_scene();
        let frame = frame_rects(BENCH_SIZE.0, BENCH_SIZE.1, 0);

        rects.available = true;
        rects.golden = correctness.clone();
        rects.unsupported = golden::rects(&scene).err().map(|e| e.to_string());
        match features::time_runs("frame", BENCH_SIZE, BENCH_RUNS, BENCH_BUDGET, || {
            gpu.draw_and_wait(target, &frame, BENCH_SIZE)
        }) {
            Ok(t) => rects.offscreen.push(t),
            Err(e) => rects.errors.push(e),
        }
    }

    /// Checks and times Vello's compute renderer offscreen, once, and keeps it for the
    /// window if it starts.
    fn check_vello(&mut self) {
        let Self {
            gpu: Some(gpu),
            chosen: report,
            vello,
            ..
        } = self
        else {
            return;
        };
        let (scene, images) = features::feature_scene();
        let frame = frame_rects(BENCH_SIZE.0, BENCH_SIZE.1, 0);
        let mut v = match VelloGpu::new(&gpu.adapter, &gpu.device) {
            Ok(v) => v,
            Err(e) => return report.errors.push(e),
        };
        report.available = true;
        let (device, queue) = (&gpu.device, &gpu.queue);

        let golden_scene = golden::scene();
        let size = golden::SIZE;
        let encoded = vello_scene::encode(&golden_scene, &ImageStore::new(0), 1.0);
        match v.read(device, queue, &encoded, (size, size)) {
            Ok(px) => {
                report.golden =
                    golden::max_difference(&golden::reference(&golden_scene), &px, size, size).map(
                        |d| Correctness {
                            width: size,
                            height: size,
                            max_difference: d,
                            tolerance: golden::TOLERANCE,
                            pass: d <= golden::TOLERANCE,
                        },
                    );
            }
            Err(e) => report.errors.push(e),
        }

        let scale = 2.0;
        let n = (FEATURE_SIZE * scale) as u32;
        match ReferenceRenderer::new(scale).render(&scene, &images) {
            Ok(reference) => {
                let encoded = vello_scene::encode(&scene, &images, scale);
                match v.read(device, queue, &encoded, (n, n)) {
                    Ok(px) => report.features = features::compare(&reference, &px, n, n),
                    Err(e) => report.errors.push(e),
                }
            }
            Err(e) => report
                .errors
                .push(format!("the reference renderer failed: {e:?}")),
        }

        let frame_scene = vello_scene::from_rects(&frame);
        let big = vello_scene::encode(&scene, &images, BENCH_SIZE.0 as f32 / FEATURE_SIZE);
        for (name, s) in [("frame", &frame_scene), ("features", &big)] {
            match features::time_runs(name, BENCH_SIZE, BENCH_RUNS, BENCH_BUDGET, || {
                v.render_and_wait(device, queue, s, BENCH_SIZE)
            }) {
                Ok(t) => report.offscreen.push(t),
                Err(e) => report.errors.push(e),
            }
        }
        *vello = Some(v);
    }

    /// Checks and times vello_gpu offscreen, once, and keeps it for the window.
    fn check_strips(&mut self) {
        let Self {
            gpu: Some(gpu),
            chosen: report,
            strips,
            ..
        } = self
        else {
            return;
        };
        let (device, queue) = (&gpu.device, &gpu.queue);
        let mut s = StripsGpu::default();
        report.available = true;
        let golden_scene = golden::scene();
        let size = golden::SIZE;
        let encoded = strips::encode(&golden_scene, &ImageStore::new(0), 1.0);
        match encoded.map(|e| s.read(device, queue, &e)) {
            Some(Ok(px)) => {
                report.golden =
                    golden::max_difference(&golden::reference(&golden_scene), &px, size, size).map(
                        |d| Correctness {
                            width: size,
                            height: size,
                            max_difference: d,
                            tolerance: golden::TOLERANCE,
                            pass: d <= golden::TOLERANCE,
                        },
                    );
            }
            Some(Err(e)) => return report.errors.push(e),
            None => return report.errors.push("the golden scene is too large".into()),
        }
        let (scene, images) = features::feature_scene();
        let scale = 2.0;
        let n = (FEATURE_SIZE * scale) as u32;
        if let (Ok(reference), Some(encoded)) = (
            ReferenceRenderer::new(scale).render(&scene, &images),
            strips::encode(&scene, &images, scale),
        ) {
            match s.read(device, queue, &encoded) {
                Ok(px) => report.features = features::compare(&reference, &px, n, n),
                Err(e) => report.errors.push(e),
            }
        }
        let frame = frame_rects(BENCH_SIZE.0, BENCH_SIZE.1, 0);
        let timed = [
            (
                "frame",
                strips::from_rects(&frame, BENCH_SIZE.0, BENCH_SIZE.1),
            ),
            (
                "features",
                strips::encode(&scene, &images, BENCH_SIZE.0 as f32 / FEATURE_SIZE),
            ),
        ];
        for (name, encoded) in timed {
            let Some(encoded) = encoded else { continue };
            match features::time_runs(name, BENCH_SIZE, BENCH_RUNS, BENCH_BUDGET, || {
                s.render_and_wait(device, queue, &encoded)
            }) {
                Ok(t) => report.offscreen.push(t),
                Err(e) => report.errors.push(e),
            }
        }
        *strips = Some(s);
    }

    /// Sets up a stress run on the window's size: compares each scene's pixels with
    /// the CPU reference (vello_gpu only), times one full frame of each offscreen and
    /// writes the pictures, once.
    fn check_stress(&mut self, window: &Window) {
        let Some(gpu) = &self.gpu else { return };
        let (device, queue) = (&gpu.device, &gpu.queue);
        let renderer = self.options.renderer;
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let scale = window.scale_factor();
        let refresh_hz = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .map(|mhz| f64::from(mhz) / 1000.0);
        let suite = Suite::new();
        let images = suite.images();
        let mut strips = (renderer == Renderer::VelloGpu).then(StripsGpu::default);
        let playable: Vec<Stress> = Stress::SUITE
            .into_iter()
            .filter(|s| s.in_scene_format() || strips.is_some())
            .collect();
        let mut checks = vec![SceneChecks::default(); Stress::SUITE.len()];
        let logical = stress::logical_size(w, h, scale);
        // Exactly the check size: at scale 1 there is no rounding to work around.
        let check_logical = tessryn_types::Size::new(CHECK_SIZE.0 as f32, CHECK_SIZE.1 as f32);
        let snapshots = self.options.snapshots.clone();
        let save = |name: String, px: &[u8], (pw, ph): (u32, u32)| {
            let Some(dir) = &snapshots else { return Ok(()) };
            let file = stress::bmp(pw, ph, px).ok_or("a snapshot has the wrong size")?;
            std::fs::create_dir_all(dir)
                .and_then(|()| std::fs::write(dir.join(format!("{name}.bmp")), file))
                .map_err(|e| format!("couldn't write a snapshot: {e}"))
        };
        for (i, scene) in Stress::SUITE.into_iter().enumerate() {
            let check = &mut checks[i];
            let name = scene.name();
            if !playable.contains(&scene) {
                check.errors.push(
                    "Tessryn's scene format can't express this scene, so the CPU renderer can't draw it"
                        .into(),
                );
                continue;
            }
            // The CPU reference at the check size, for the comparison and the pictures.
            let reference = suite
                .scene(scene, CHECK_FRAME, check_logical)
                .map(|s| (ReferenceRenderer::new(1.0).render(&s, images), s));
            if let Some((Ok(pixmap), _)) = &reference {
                let px: Vec<u8> = (0..pixmap.height())
                    .flat_map(|y| (0..pixmap.width()).map(move |x| (x, y)))
                    .flat_map(|(x, y)| pixmap.rgba8(x, y))
                    .collect();
                if let Err(e) = save(format!("cpu-{name}"), &px, CHECK_SIZE) {
                    check.errors.push(e);
                }
            }
            let mut frame = 0;
            let timed = match &mut strips {
                None => features::time_runs(name, (w, h), STRESS_RUNS, STRESS_BUDGET, || {
                    frame += 1;
                    let s = suite.scene(scene, frame, logical).ok_or("no scene")?;
                    ReferenceRenderer::new(scale as f32)
                        .render(&s, images)
                        .map(|_| ())
                        .map_err(|e| format!("the CPU renderer failed: {e:?}"))
                }),
                Some(strips) => {
                    let checked = match &reference {
                        Some((Ok(pixmap), s)) => strips::encode(s, images, 1.0)
                            .ok_or_else(|| "the check scene is too large".to_owned())
                            .and_then(|e| strips.read(device, queue, &e))
                            .inspect(|px| {
                                check.correctness =
                                    features::compare(pixmap, px, CHECK_SIZE.0, CHECK_SIZE.1);
                            }),
                        Some((Err(e), _)) => Err(format!("the reference renderer failed: {e:?}")),
                        None => Encoded::extras(CHECK_FRAME, CHECK_SIZE, 1.0)
                            .and_then(|e| strips.read(device, queue, &e)),
                    };
                    match checked {
                        Ok(px) => {
                            if let Err(e) = save(format!("vello_gpu-{name}"), &px, CHECK_SIZE) {
                                check.errors.push(e);
                            }
                        }
                        Err(e) => check.errors.push(e),
                    }
                    features::time_runs(name, (w, h), STRESS_RUNS, STRESS_BUDGET, || {
                        frame += 1;
                        let encoded = match suite.scene(scene, frame, logical) {
                            Some(s) => strips::encode(&s, images, scale as f32)
                                .ok_or_else(|| "the window is too large for vello_gpu".to_owned()),
                            None => Encoded::extras(frame, (w, h), scale),
                        }?;
                        strips.render_and_wait(device, queue, &encoded)
                    })
                }
            };
            match timed {
                Ok(t) => check.offscreen = Some(t),
                Err(e) => check.errors.push(e),
            }
        }
        self.chosen.available = true;
        self.strips = strips;
        self.stress = Some(StressRun {
            suite,
            playback: Playback::new(playable),
            checks,
            cpu: CpuPresenter::default(),
            scale,
            size: (w, h),
            refresh_hz,
            drawing_s: 0.0,
        });
    }

    fn note_surface(&mut self) {
        self.surface_report = self.surface.as_ref().map(|s| SurfaceReport {
            format: format!("{:?}", s.config.format),
            present_mode: format!("{:?}", s.config.present_mode),
            width: s.config.width,
            height: s.config.height,
        });
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if let Some(run) = &mut self.stress {
            run.playback.interrupt();
            run.cpu.reset();
        }
        if let (Some(s), Some(gpu)) = (&mut self.surface, &self.gpu) {
            s.config.width = size.width.max(1);
            s.config.height = size.height.max(1);
            s.surface.configure(&gpu.device, &s.config);
        }
        self.note_surface();
    }

    /// The next surface texture, or `None` when this frame is skipped.
    fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        let (Some(s), Some(gpu)) = (&self.surface, &self.gpu) else {
            return None;
        };
        match s.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => Some(t),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                s.surface.configure(&gpu.device, &s.config);
                Some(t)
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.lifecycle.frames_skipped += 1;
                None
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.lifecycle.frames_skipped += 1;
                s.surface.configure(&gpu.device, &s.config);
                None
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.lifecycle.frames_skipped += 1;
                self.surface = None;
                if let Some(window) = self.window.clone() {
                    self.create_surface(window);
                }
                None
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                self.lifecycle.frames_skipped += 1;
                self.errors
                    .push("a validation error while getting the surface texture".into());
                None
            }
        }
    }

    fn frame(&mut self) {
        let Some(texture) = self.acquire() else {
            return;
        };
        let Some((w, h, format)) = self
            .surface
            .as_ref()
            .map(|s| (s.config.width, s.config.height, s.config.format))
        else {
            return;
        };
        let view = texture.texture.create_view(&Default::default());
        let output = Output {
            view: &view,
            format,
            size: (w, h),
        };
        let started = Instant::now();
        let (renderer, stressed) = if self.options.stress {
            (self.options.renderer, self.draw_stress(output))
        } else {
            (self.draw_plain(output), None)
        };
        let work_ms = started.elapsed().as_secs_f64() * 1000.0;
        let Some(gpu) = &self.gpu else { return };
        gpu.queue.present(texture);
        let now = Instant::now();
        let interval = self.last_present.map(|t| (now - t).as_secs_f64() * 1000.0);
        self.times.record(interval);
        if renderer == self.options.renderer {
            self.chosen_times.record(interval);
        }
        if let (Some(run), Some((at, redrawn))) = (&mut self.stress, stressed) {
            run.playback.record(at, interval, work_ms, redrawn);
            // A pause doesn't advance the suite; a slow frame does.
            run.drawing_s += interval
                .filter(|ms| !stress::is_pause(*ms, work_ms))
                .map_or(0.0, |ms| ms / 1000.0);
        }
        self.first_frame_drawn = true;
        self.last_present = Some(now);
    }

    /// Draws the stress scene playing now with the chosen renderer. Returns where the
    /// suite is and the share of the window redrawn, or `None` if nothing was drawn.
    fn draw_stress(&mut self, output: Output<'_>) -> Option<(Position, f64)> {
        let elapsed = self.stress.as_ref().map(|r| r.drawing_s)?;
        let (Some(run), Some(gpu)) = (&mut self.stress, &self.gpu) else {
            return None;
        };
        let at = run.playback.at(elapsed)?;
        let scene = run.playback.scenes()[at.index];
        let (w, h) = output.size;
        let logical = stress::logical_size(w, h, run.scale);
        let drawn = if self.options.renderer == Renderer::Cpu {
            match run.suite.scene(scene, at.frame, logical) {
                Some(s) => run.cpu.present(
                    &gpu.device,
                    &gpu.queue,
                    &s,
                    run.suite.images(),
                    run.scale as f32,
                    output,
                ),
                None => Err(format!("the CPU renderer can't draw {}", scene.name())),
            }
        } else {
            let strips = self.strips.as_mut()?;
            let encoded = match run.suite.scene(scene, at.frame, logical) {
                Some(s) => strips::encode(&s, run.suite.images(), run.scale as f32)
                    .ok_or_else(|| "the window is too large for vello_gpu".to_owned()),
                None => Encoded::extras(at.frame, (w, h), run.scale),
            };
            let ink = vello::peniko::Color::new(INK);
            encoded
                .and_then(|e| strips.present(&gpu.device, &gpu.queue, &e, ink, output))
                .map(|()| 1.0)
        };
        match drawn {
            Ok(share) => Some((at, share)),
            Err(e) => {
                if !self.chosen.errors.contains(&e) {
                    self.chosen.errors.push(e);
                }
                None
            }
        }
    }

    /// Draws the plain frame with the chosen renderer, or the rectangle path when it
    /// isn't available. Returns the renderer that drew.
    fn draw_plain(&mut self, output: Output<'_>) -> Renderer {
        let (Some(gpu), Some(target)) = (&mut self.gpu, &self.target) else {
            return Renderer::Rects;
        };
        let (w, h) = output.size;
        let rects = frame_rects(w, h, self.times.frames());
        // A renderer that isn't available here leaves the window to the rectangle
        // path, so the lifecycle still runs; those frames don't count for it.
        let renderer = match self.options.renderer {
            Renderer::Vello if self.vello.is_some() => Renderer::Vello,
            Renderer::VelloGpu if self.strips.is_some() => Renderer::VelloGpu,
            _ => Renderer::Rects,
        };
        match (renderer, &mut self.vello, &mut self.strips) {
            (Renderer::VelloGpu, _, Some(s)) => {
                let ink = vello::peniko::Color::new(INK);
                let drawn = strips::from_rects(&rects, w, h)
                    .ok_or_else(|| "the window is too large for vello_gpu".to_owned())
                    .and_then(|scene| s.present(&gpu.device, &gpu.queue, &scene, ink, output));
                if let Err(e) = drawn {
                    self.chosen.errors.push(e);
                    self.strips = None;
                }
            }
            (Renderer::Vello, Some(vello), _) => {
                let scene = vello_scene::from_rects(&rects);
                let ink = vello::peniko::Color::new(INK);
                if let Err(e) = vello.present(&gpu.device, &gpu.queue, &scene, ink, output) {
                    self.chosen.errors.push(e);
                    self.vello = None;
                }
            }
            _ => {
                let [r, g, b, a] = INK.map(f64::from);
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                gpu.draw(
                    &mut encoder,
                    target,
                    output,
                    wgpu::Color { r, g, b, a },
                    &rects,
                );
                gpu.queue.submit([encoder.finish()]);
            }
        }
        renderer
    }
}

/// The wgpu instance settings, from the environment (`WGPU_BACKEND` and so on).
fn instance_descriptor() -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor::new_without_display_handle_from_env()
}

/// What a frame draws: the golden scene scaled to fit, and a bar that moves one step
/// per frame so a person can see frames arriving.
pub fn frame_rects(width: u32, height: u32, frame: u64) -> Vec<RectInstance> {
    let (w, h) = (width as f32, height as f32);
    let scale = (w.min(h) * 0.8 / golden::SIZE as f32).max(0.0);
    let (ox, oy) = (
        (w - golden::SIZE as f32 * scale) / 2.0,
        (h - golden::SIZE as f32 * scale) / 2.0,
    );
    let mut rects: Vec<RectInstance> = golden::rects(&golden::scene())
        .expect("the golden scene is drawable")
        .into_iter()
        .map(|r| RectInstance {
            rect: [
                ox + r.rect[0] * scale,
                oy + r.rect[1] * scale,
                r.rect[2] * scale,
                r.rect[3] * scale,
            ],
            color: r.color,
        })
        .collect();
    let bar = (w / 8.0).max(1.0);
    let x = (frame as f32 * 4.0) % (w + bar) - bar;
    rects.push(RectInstance {
        rect: [x, h - h / 16.0, bar, h / 32.0],
        color: [0.753, 0.349, 0.173, 1.0],
    });
    rects
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.lifecycle.resumed += 1;
        let window = match &self.window {
            Some(w) => w.clone(),
            None => {
                let attrs = Window::default_attributes().with_title("Tessryn B02 spike");
                match event_loop.create_window(attrs) {
                    Ok(w) => {
                        let w = Arc::new(w);
                        self.window = Some(w.clone());
                        w
                    }
                    Err(e) => {
                        self.error(format!("couldn't create a window: {e}"));
                        return event_loop.exit();
                    }
                }
            }
        };
        self.last_present = None;
        if let Some(run) = &mut self.stress {
            run.playback.interrupt();
            run.cpu.reset();
        }
        self.create_surface(window.clone());
        window.request_redraw();
        self.write_report();
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        // Android destroys the native window on suspend: drop the surface with it.
        self.lifecycle.suspended += 1;
        self.surface = None;
        self.write_report();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.lifecycle.resized += 1;
                self.resize(size);
                self.write_report();
            }
            WindowEvent::RedrawRequested => self.frame(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Ask for the next frame here, not while drawing one: iOS ignores a redraw
        // request made during a redraw.
        if self.surface.is_some()
            && let Some(w) = &self.window
        {
            w.request_redraw();
        }
        // A stress run times its resize and its end in seconds of drawing.
        let elapsed = match &self.stress {
            Some(run) => Duration::from_secs_f64(run.drawing_s),
            None => self.clock.elapsed(),
        };
        if let Some(after) = self.options.resize_after
            && elapsed >= after
            && !self.resize_requested
        {
            self.resize_requested = true;
            if let Some(w) = &self.window {
                let size = w.inner_size();
                let _ = w
                    .request_inner_size(PhysicalSize::new(size.width * 3 / 4, size.height * 3 / 4));
            }
        }
        if self.options.run_for.is_some_and(|limit| elapsed >= limit) {
            event_loop.exit();
        }
        if self.last_write.elapsed() >= Duration::from_secs(1) {
            self.write_report();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_fit_the_golden_scene_and_move_the_bar() {
        let a = frame_rects(800, 400, 0);
        assert_eq!(a.len(), 5, "four golden rects and the bar");
        let bg = a[0].rect;
        assert_eq!(bg[2], bg[3], "square");
        assert!(
            (bg[2] - 320.0).abs() < 1e-3,
            "80% of the short side: {bg:?}"
        );
        assert!(
            (bg[0] - 240.0).abs() < 1e-3 && (bg[1] - 40.0).abs() < 1e-3,
            "centred: {bg:?}"
        );
        let b = frame_rects(800, 400, 10);
        assert!(
            (b[4].rect[0] - a[4].rect[0] - 40.0).abs() < 1e-3,
            "4 px a frame"
        );
        assert!(
            frame_rects(1, 1, 1_000_000)
                .iter()
                .all(|r| r.rect.iter().all(|v| v.is_finite()))
        );
    }
}

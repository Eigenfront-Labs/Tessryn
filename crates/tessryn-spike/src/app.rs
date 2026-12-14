//! The window side of the spike: lifecycle, surface, frame loop and the report.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::golden::{self, RectInstance};
use crate::gpu::{Gpu, Output, Target};
use crate::report::{
    Correctness, FrameTimes, Lifecycle, REPORT_VERSION, Report, SurfaceReport, platform,
};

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
}

impl App {
    fn new(options: Options) -> Self {
        let now = Instant::now();
        Self {
            options,
            started: now,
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

    fn note_surface(&mut self) {
        self.surface_report = self.surface.as_ref().map(|s| SurfaceReport {
            format: format!("{:?}", s.config.format),
            present_mode: format!("{:?}", s.config.present_mode),
            width: s.config.width,
            height: s.config.height,
        });
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if let (Some(s), Some(gpu)) = (&mut self.surface, &self.gpu) {
            s.config.width = size.width.max(1);
            s.config.height = size.height.max(1);
            s.surface.configure(&gpu.device, &s.config);
        }
        self.note_surface();
    }

    fn frame(&mut self) {
        let (Some(s), Some(gpu), Some(target)) = (&self.surface, &mut self.gpu, &self.target)
        else {
            return;
        };
        let texture = match s.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                s.surface.configure(&gpu.device, &s.config);
                t
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.lifecycle.frames_skipped += 1;
                return;
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.lifecycle.frames_skipped += 1;
                s.surface.configure(&gpu.device, &s.config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.lifecycle.frames_skipped += 1;
                self.surface = None;
                if let Some(window) = self.window.clone() {
                    self.create_surface(window);
                }
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                self.lifecycle.frames_skipped += 1;
                self.errors
                    .push("a validation error while getting the surface texture".into());
                return;
            }
        };
        let (w, h) = (s.config.width, s.config.height);
        let rects = frame_rects(w, h, self.times.frames());
        let view = texture.texture.create_view(&Default::default());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let ink = wgpu::Color {
            r: 0.078,
            g: 0.094,
            b: 0.157,
            a: 1.0,
        };
        let output = Output {
            view: &view,
            format: s.config.format,
            size: (w, h),
        };
        gpu.draw(&mut encoder, target, output, ink, &rects);
        gpu.queue.submit([encoder.finish()]);
        gpu.queue.present(texture);
        let now = Instant::now();
        let interval = self.last_present.map(|t| (now - t).as_secs_f64() * 1000.0);
        self.times.record(interval);
        self.last_present = Some(now);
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
        let elapsed = self.started.elapsed();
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

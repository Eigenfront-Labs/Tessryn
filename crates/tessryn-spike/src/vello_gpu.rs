//! The Vello side of the ADR-0005 comparison: renders a Vello scene into a storage
//! texture, then reads it back or copies it onto the window's surface.

use std::collections::HashMap;
use std::num::NonZeroUsize;

use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions};

use crate::features::{padded_row, unpad};
use crate::gpu::Output;

/// Vello's output: it writes RGBA8 through a storage binding.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

struct Canvas {
    size: (u32, u32),
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// Vello's renderer and the textures it draws into.
pub struct VelloGpu {
    renderer: Renderer,
    canvas: Option<Canvas>,
    blitters: HashMap<wgpu::TextureFormat, wgpu::util::TextureBlitter>,
}

impl VelloGpu {
    /// Builds Vello's pipelines on `device`, with area anti-aliasing only. Vello runs
    /// compute shaders with indirect dispatch and unpacks half floats, so a device
    /// without all three gets an error here, not a crash later: the iOS simulator lacks
    /// indirect execution, and the emulator's llvmpipe lacks half-float unpacking.
    pub fn new(adapter: &wgpu::Adapter, device: &wgpu::Device) -> Result<Self, String> {
        let needed = wgpu::DownlevelFlags::COMPUTE_SHADERS
            | wgpu::DownlevelFlags::INDIRECT_EXECUTION
            | wgpu::DownlevelFlags::SHADER_F16_IN_F32;
        let missing = needed - adapter.get_downlevel_capabilities().flags;
        if !missing.is_empty() {
            return Err(format!(
                "Vello needs {missing:?}, which this device doesn't support"
            ));
        }
        let renderer = Renderer::new(
            device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                num_init_threads: NonZeroUsize::new(1),
                pipeline_cache: None,
            },
        )
        .map_err(|e| format!("Vello couldn't start: {e}"))?;
        Ok(Self {
            renderer,
            canvas: None,
            blitters: HashMap::new(),
        })
    }

    fn canvas(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &Canvas {
        if self.canvas.as_ref().is_none_or(|c| c.size != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vello canvas"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.canvas = Some(Canvas {
                size,
                texture,
                view,
            });
        }
        self.canvas.as_ref().expect("created above")
    }

    /// Renders `scene` over `base` into the canvas, sized `size`.
    fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &vello::Scene,
        size: (u32, u32),
        base: vello::peniko::Color,
    ) -> Result<(), String> {
        self.canvas(device, size);
        let canvas = self.canvas.as_ref().expect("created above");
        self.renderer
            .render_to_texture(
                device,
                queue,
                scene,
                &canvas.view,
                &RenderParams {
                    base_color: base,
                    width: size.0,
                    height: size.1,
                    antialiasing_method: AaConfig::Area,
                },
            )
            .map_err(|e| format!("Vello couldn't render: {e}"))
    }

    /// Renders `scene` and waits for the GPU to finish.
    pub fn render_and_wait(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &vello::Scene,
        size: (u32, u32),
    ) -> Result<(), String> {
        self.render(
            device,
            queue,
            scene,
            size,
            vello::peniko::Color::TRANSPARENT,
        )?;
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|e| format!("waiting for Vello failed: {e}"))
    }

    /// Renders `scene` and reads the pixels back: RGBA8 rows, straight alpha.
    pub fn read(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &vello::Scene,
        size: (u32, u32),
    ) -> Result<Vec<u8>, String> {
        self.render(
            device,
            queue,
            scene,
            size,
            vello::peniko::Color::TRANSPARENT,
        )?;
        let canvas = self.canvas.as_ref().expect("rendered above");
        let padded = padded_row(size.0);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vello readback"),
            size: u64::from(padded) * u64::from(size.1),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            canvas.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(size.1),
                },
            },
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("waiting for the Vello readback failed: {e}"))?;
        rx.recv()
            .map_err(|_| "the Vello readback never finished".to_owned())?
            .map_err(|e| format!("couldn't map the Vello readback: {e}"))?;
        let data = slice
            .get_mapped_range()
            .map_err(|e| format!("couldn't read the Vello readback: {e}"))?
            .to_vec();
        buffer.unmap();
        Ok(unpad(&data, size.0, size.1, padded))
    }

    /// Renders `scene` over `base` and copies it onto `output`, a surface texture.
    /// This submits the work itself.
    pub fn present(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &vello::Scene,
        base: vello::peniko::Color,
        output: Output<'_>,
    ) -> Result<(), String> {
        let Output {
            view: target,
            format,
            size,
        } = output;
        self.render(device, queue, scene, size, base)?;
        let blitter = self
            .blitters
            .entry(format)
            .or_insert_with(|| wgpu::util::TextureBlitter::new(device, format));
        let canvas = self.canvas.as_ref().expect("rendered above");
        let mut encoder = device.create_command_encoder(&Default::default());
        blitter.copy(device, &mut encoder, &canvas.view, target);
        queue.submit([encoder.finish()]);
        Ok(())
    }
}

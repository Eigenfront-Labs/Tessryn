//! Draws [`crate::strips`] scenes with vello_gpu, offscreen or onto the window.

use std::collections::HashMap;

use vello_gpu::TextureId;
use vello_gpu::peniko;

use crate::features::{padded_row, unpad};
use crate::gpu::Output;
use crate::strips::{Encoded, Upload};

/// Render options that clear the target to `base` first.
fn options<'a>(base: peniko::Color) -> vello_gpu::RenderOptions<'a> {
    let mut o = vello_gpu::RenderOptions::default();
    o.target_init =
        vello_gpu::TargetInit::Clear(vello_gpu::ClearSettings::Viewport { color: base });
    o
}

struct Setup {
    renderer: vello_gpu::Renderer,
    resources: vello_gpu::Resources,
}

/// vello_gpu's renderers, one per target format (it follows size changes itself); the
/// offscreen texture it draws into for checks and timing; and the uploaded images.
#[derive(Default)]
pub struct StripsGpu {
    setups: HashMap<wgpu::TextureFormat, Setup>,
    canvas: Option<((u32, u32), wgpu::Texture, wgpu::TextureView)>,
    textures: HashMap<TextureId, wgpu::TextureView>,
}

impl StripsGpu {
    /// Uploads `image` once; later scenes reuse the texture.
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, image: &Upload) {
        if self.textures.contains_key(&image.id) {
            return;
        }
        let size = wgpu::Extent3d {
            width: image.width,
            height: image.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vello_gpu image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            &image.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            size,
        );
        self.textures
            .insert(image.id, texture.create_view(&Default::default()));
    }

    fn setup(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> &mut Setup {
        self.setups.entry(format).or_insert_with(|| {
            // The size only sizes first allocations; render() follows each target's size.
            let (renderer, resources) = vello_gpu::Renderer::new(
                device,
                queue,
                &vello_gpu::RenderTargetConfig {
                    format,
                    width: 1,
                    height: 1,
                },
            );
            Setup {
                renderer,
                resources,
            }
        })
    }

    /// Builds the renderer for `format` now, so the first frame doesn't pay for it.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) {
        self.setup(device, queue, format);
    }

    fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoded: &Encoded,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        base: peniko::Color,
    ) -> Result<(), String> {
        for image in &encoded.images {
            self.upload(device, queue, image);
        }
        let mut bindings = vello_gpu::TextureBindings::new();
        for image in &encoded.images {
            bindings.insert(image.id, self.textures[&image.id].clone());
        }
        let scene = &encoded.scene;
        let s = self.setup(device, queue, format);
        let mut encoder = device.create_command_encoder(&Default::default());
        s.renderer
            .render(
                scene,
                &mut s.resources,
                &mut encoder,
                vello_gpu::RenderTarget {
                    view: target,
                    depth_view: None,
                },
                &bindings,
                options(base),
            )
            .map_err(|e| format!("vello_gpu couldn't render: {e:?}"))?;
        queue.submit([encoder.finish()]);
        Ok(())
    }

    fn canvas(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
    ) -> (wgpu::Texture, wgpu::TextureView) {
        if self.canvas.as_ref().is_none_or(|c| c.0 != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vello_gpu canvas"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.canvas = Some((size, texture, view));
        }
        let c = self.canvas.as_ref().expect("created above");
        (c.1.clone(), c.2.clone())
    }

    /// Draws `scene` offscreen and waits for the GPU to finish.
    pub fn render_and_wait(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoded: &Encoded,
    ) -> Result<(), String> {
        let size = (
            u32::from(encoded.scene.width()),
            u32::from(encoded.scene.height()),
        );
        let (_, view) = self.canvas(device, size);
        self.draw(
            device,
            queue,
            encoded,
            &view,
            wgpu::TextureFormat::Rgba8Unorm,
            peniko::Color::TRANSPARENT,
        )?;
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|e| format!("waiting for vello_gpu failed: {e}"))
    }

    /// Draws `scene` offscreen and reads it back: RGBA8 rows, premultiplied.
    pub fn read(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoded: &Encoded,
    ) -> Result<Vec<u8>, String> {
        let size = (
            u32::from(encoded.scene.width()),
            u32::from(encoded.scene.height()),
        );
        let (texture, view) = self.canvas(device, size);
        self.draw(
            device,
            queue,
            encoded,
            &view,
            wgpu::TextureFormat::Rgba8Unorm,
            peniko::Color::TRANSPARENT,
        )?;
        let padded = padded_row(size.0);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vello_gpu readback"),
            size: u64::from(padded) * u64::from(size.1),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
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
            .map_err(|e| format!("waiting for the vello_gpu readback failed: {e}"))?;
        rx.recv()
            .map_err(|_| "the vello_gpu readback never finished".to_owned())?
            .map_err(|e| format!("couldn't map the vello_gpu readback: {e}"))?;
        let data = slice
            .get_mapped_range()
            .map_err(|e| format!("couldn't read the vello_gpu readback: {e}"))?
            .to_vec();
        buffer.unmap();
        Ok(unpad(&data, size.0, size.1, padded))
    }

    /// Draws `scene` over `base` straight onto `output`, a surface texture. Submits.
    pub fn present(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoded: &Encoded,
        base: peniko::Color,
        output: Output<'_>,
    ) -> Result<(), String> {
        self.draw(device, queue, encoded, output.view, output.format, base)
    }
}

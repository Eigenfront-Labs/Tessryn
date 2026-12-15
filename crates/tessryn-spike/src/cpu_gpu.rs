//! The "no Vello" side of the stress test (ADR-0005): Tessryn's own CPU reference
//! renderer draws each frame, redrawing only what changed since the last one, and the
//! GPU just shows the picture. Only the changed pixels are converted and uploaded.

use std::collections::HashMap;

use tessryn_scene::{Damage, ImageStore, Pixmap, ReferenceRenderer, Scene};

use crate::gpu::Output;
use crate::stress::damage_box;

/// Draws scenes on the CPU and presents them through a texture.
#[derive(Default)]
pub struct CpuPresenter {
    pixmap: Option<Pixmap>,
    previous: Option<Scene>,
    canvas: Option<((u32, u32), wgpu::Texture, wgpu::TextureView)>,
    blitters: HashMap<wgpu::TextureFormat, wgpu::util::TextureBlitter>,
    rgba: Vec<u8>,
}

impl CpuPresenter {
    /// Forgets the last frame, so the next one is drawn in full: after a resize or
    /// when the surface was recreated.
    pub fn reset(&mut self) {
        self.previous = None;
    }

    /// Draws `scene` at `scale` pixels per logical unit, redrawing only what changed
    /// since the last call, and copies it onto `output`. Returns the share of the
    /// picture redrawn, 0 to 1.
    pub fn present(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        images: &ImageStore,
        scale: f32,
        output: Output<'_>,
    ) -> Result<f64, String> {
        let renderer = ReferenceRenderer::new(scale);
        let size = renderer.target_size(scene);
        if self.pixmap.as_ref().map(|p| (p.width(), p.height())) != Some(size) {
            self.pixmap = Some(Pixmap::new(size.0, size.1));
            self.previous = None;
        }
        let damage = match &self.previous {
            Some(old) => Scene::damage(old, scene),
            None => Damage::Full,
        };
        let pixmap = self.pixmap.as_mut().expect("made above");
        renderer
            .render_damage(scene, images, pixmap, damage)
            .map_err(|e| format!("the CPU renderer failed: {e:?}"))?;
        self.previous = Some(scene.clone());

        if self.canvas.as_ref().map(|c| c.0) != Some(size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cpu canvas"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.canvas = Some((size, texture, view));
            // A new canvas holds nothing: upload all of it.
            return self.upload_and_show(device, queue, Damage::Full, scale, output);
        }
        self.upload_and_show(device, queue, damage, scale, output)
    }

    fn upload_and_show(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        damage: Damage,
        scale: f32,
        output: Output<'_>,
    ) -> Result<f64, String> {
        let pixmap = self.pixmap.as_ref().expect("drawn before upload");
        let (cw, ch) = (pixmap.width(), pixmap.height());
        let (_, texture, view) = self.canvas.as_ref().expect("made before upload");
        let mut share = 0.0;
        if let Some((x0, y0, w, h)) = damage_box(damage, scale, (cw, ch)) {
            self.rgba.clear();
            self.rgba.reserve((w * h * 4) as usize);
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    self.rgba.extend_from_slice(&pixmap.rgba8(x, y));
                }
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &self.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            share = f64::from(w) * f64::from(h) / (f64::from(cw) * f64::from(ch));
        }
        let blitter = self
            .blitters
            .entry(output.format)
            .or_insert_with(|| wgpu::util::TextureBlitter::new(device, output.format));
        let mut encoder = device.create_command_encoder(&Default::default());
        blitter.copy(device, &mut encoder, view, output.view);
        queue.submit([encoder.finish()]);
        Ok(share)
    }
}

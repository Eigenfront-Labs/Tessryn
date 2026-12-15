//! The wgpu side of the spike: one instanced rectangle pipeline per target format,
//! and the golden scene drawn offscreen and read back.

use std::collections::HashMap;

use crate::golden::{self, RectInstance};
use crate::report::{AdapterReport, Correctness};

/// The most rectangles one draw can hold.
pub const MAX_RECTS: usize = 64;

const INSTANCE_BYTES: u64 = 32;
const GOLDEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A device and the spike's pipelines.
pub struct Gpu {
    offscreen: Option<((u32, u32), wgpu::Texture, wgpu::TextureView)>,
    /// The adapter in use.
    pub adapter: wgpu::Adapter,
    /// The device.
    pub device: wgpu::Device,
    /// Its queue.
    pub queue: wgpu::Queue,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    bind_layout: wgpu::BindGroupLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

/// Buffers for one target: the view size and the rectangles.
pub struct Target {
    view: wgpu::Buffer,
    instances: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Where a pass draws: a texture view, its format and its size in pixels.
#[derive(Clone, Copy)]
pub struct Output<'a> {
    /// The view the pass clears and draws into.
    pub view: &'a wgpu::TextureView,
    /// The view's texture format, which picks the pipeline.
    pub format: wgpu::TextureFormat,
    /// Width and height in pixels.
    pub size: (u32, u32),
}

impl Gpu {
    /// Picks an adapter that can draw to `surface` and opens a device on it.
    pub async fn new(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'_>,
    ) -> Result<Self, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(surface),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("no GPU adapter for this surface: {e}"))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("tessryn-spike"),
                // Everything the adapter offers: Vello's compute stages need storage
                // buffers that the WebGL2 defaults don't include.
                required_limits: adapter.limits(),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("couldn't open the GPU device: {e}"))?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rects"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rects"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        Ok(Self {
            adapter,
            device,
            queue,
            shader,
            layout,
            bind_layout,
            pipelines: HashMap::new(),
            offscreen: None,
        })
    }

    /// What the adapter says about itself.
    pub fn adapter_report(&self) -> AdapterReport {
        let info = self.adapter.get_info();
        AdapterReport {
            name: info.name,
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
            driver: format!("{} {}", info.driver, info.driver_info)
                .trim()
                .to_owned(),
        }
    }

    fn pipeline(&mut self, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        let (device, shader, layout) = (&self.device, &self.shader, &self.layout);
        self.pipelines.entry(format).or_insert_with(|| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rects"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: INSTANCE_BYTES,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    /// Buffers for a new target.
    pub fn target(&self) -> Target {
        let view = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rects"),
            size: INSTANCE_BYTES * MAX_RECTS as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view"),
            layout: &self.bind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        Target {
            view,
            instances,
            bind,
        }
    }

    /// Records a pass that clears `output` to `clear` and draws `rects` over it.
    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &Target,
        output: Output<'_>,
        clear: wgpu::Color,
        rects: &[RectInstance],
    ) {
        let Output { view, format, size } = output;
        let rects = &rects[..rects.len().min(MAX_RECTS)];
        self.queue.write_buffer(
            &target.view,
            0,
            &floats(&[size.0 as f32, size.1 as f32, 0.0, 0.0]),
        );
        let data: Vec<f32> = rects
            .iter()
            .flat_map(|r| r.rect.into_iter().chain(r.color))
            .collect();
        if !data.is_empty() {
            self.queue
                .write_buffer(&target.instances, 0, &floats(&data));
        }
        let pipeline = self.pipeline(format).clone();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rects"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &target.bind, &[]);
        pass.set_vertex_buffer(0, target.instances.slice(..));
        pass.draw(0..4, 0..rects.len() as u32);
    }

    /// Draws the golden scene offscreen, reads it back and compares it with the CPU
    /// reference renderer.
    /// Draws `rects` offscreen at `size` and waits for the GPU to finish: one timed
    /// run of the rectangle path.
    pub fn draw_and_wait(
        &mut self,
        target: &Target,
        rects: &[RectInstance],
        size: (u32, u32),
    ) -> Result<(), String> {
        if self.offscreen.as_ref().is_none_or(|o| o.0 != size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: GOLDEN_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.offscreen = Some((size, texture, view));
        }
        let view = self.offscreen.as_ref().expect("created above").2.clone();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.draw(
            &mut encoder,
            target,
            Output {
                view: &view,
                format: GOLDEN_FORMAT,
                size,
            },
            wgpu::Color::TRANSPARENT,
            rects,
        );
        self.queue.submit([encoder.finish()]);
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|e| format!("waiting for the rectangle path failed: {e}"))
    }

    pub fn check_golden(&mut self) -> Result<Correctness, String> {
        let scene = golden::scene();
        let rects = golden::rects(&scene).map_err(|e| e.to_string())?;
        let size = golden::SIZE;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("golden"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: GOLDEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let bytes_per_row = size * 4; // 256: already a multiple of the copy alignment
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("golden readback"),
            size: u64::from(bytes_per_row * size),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let target = self.target();
        let view = texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.draw(
            &mut encoder,
            &target,
            Output {
                view: &view,
                format: GOLDEN_FORMAT,
                size: (size, size),
            },
            wgpu::Color::TRANSPARENT,
            &rects,
        );
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(size),
                },
            },
            wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("waiting for the golden readback failed: {e}"))?;
        rx.recv()
            .map_err(|_| "the golden readback never finished".to_owned())?
            .map_err(|e| format!("couldn't map the golden readback: {e}"))?;
        let pixels = slice
            .get_mapped_range()
            .map_err(|e| format!("couldn't read the golden readback: {e}"))?
            .to_vec();
        readback.unmap();
        let max_difference =
            golden::max_difference(&golden::reference(&scene), &pixels, size, size)
                .ok_or("the golden readback has the wrong size")?;
        Ok(Correctness {
            width: size,
            height: size,
            max_difference,
            tolerance: golden::TOLERANCE,
            pass: max_difference <= golden::TOLERANCE,
        })
    }
}

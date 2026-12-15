//! The vello_gpu side of the ADR-0005 comparison: Vello's sparse-strips renderer,
//! which prepares paths on the CPU and draws with ordinary vertex and fragment shaders
//! (no compute), so it needs none of the capabilities compute Vello does.
//!
//! This module only translates scenes; [`crate::strips_gpu`] draws them.

use vello_gpu::kurbo::{Affine, Shape, Stroke};
use vello_gpu::peniko::{self, ImageBrush, ImageQuality, ImageSampler};
use vello_gpu::{ImageSource, PaintType, TextureId, TextureRegion};

use tessryn_scene::{Command, DrawOp, ImageStore, Scene};
use tessryn_types::ImageId;

use crate::golden::RectInstance;
use crate::vello_scene::{affine, brush, color, image_placement, kurbo_rect, rounded, straight};

/// Path flattening tolerance, in device pixels.
const TOLERANCE: f64 = 0.1;

/// The widest or tallest scene vello_gpu draws: it rounds sides up to its 4-pixel
/// tiles in `u16` and panics past 65535, so the last whole tile ends at 65532.
pub const MAX_SIDE: u16 = 65532;

/// An image a scene draws, ready to upload: vello_gpu reads images only from textures
/// it is handed at render time, as premultiplied RGBA8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    /// The texture handle the scene's image paint refers to.
    pub id: TextureId,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Premultiplied RGBA8 rows.
    pub pixels: Vec<u8>,
}

/// A vello_gpu scene and the images it draws, each listed once.
pub struct Encoded {
    /// The scene.
    pub scene: vello_gpu::Scene,
    /// The images the scene's paints refer to.
    pub images: Vec<Upload>,
}

impl Encoded {
    /// Frame `frame` of the stress scene only vello_gpu draws, `size` pixels at
    /// `scale` pixels per logical unit, or an error when vello_gpu can't hold it.
    pub fn extras(frame: u64, size: (u32, u32), scale: f64) -> Result<Encoded, String> {
        let side = |v: u32| {
            u16::try_from(v)
                .ok()
                .filter(|v| (1..=MAX_SIDE).contains(v))
                .ok_or_else(|| format!("{v} pixels is too large for vello_gpu"))
        };
        Ok(Encoded {
            scene: crate::extras::scene(frame, side(size.0)?, side(size.1)?, scale),
            images: Vec::new(),
        })
    }
}

/// The texture handle for a Tessryn image: generation and index, so a reused slot
/// gets a new handle.
pub fn texture_id(id: ImageId) -> TextureId {
    let raw = tessryn_types::ArenaId::raw(id);
    TextureId((u64::from(raw.generation()) << 32) | u64::from(raw.index()))
}

/// `px`, straight-alpha RGBA8, premultiplied, rounding to nearest.
pub fn premultiply(px: [u8; 4]) -> [u8; 4] {
    let a = u32::from(px[3]);
    let m = |c: u8| ((u32::from(c) * a + 127) / 255) as u8;
    [m(px[0]), m(px[1]), m(px[2]), px[3]]
}

fn upload(id: ImageId, images: &ImageStore) -> Option<Upload> {
    let img = images.get(id)?;
    let (width, height) = (img.width(), img.height());
    let pixels = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| premultiply(img.pixel(x, y)))
        .collect();
    Some(Upload {
        id: texture_id(id),
        width,
        height,
        pixels,
    })
}

/// A scene side in device pixels, or `None` when it is empty or beyond [`MAX_SIDE`].
fn device_px(v: f32, scale: f32) -> Option<u16> {
    let px = (v * scale).ceil();
    (px >= 1.0 && px <= f32::from(MAX_SIDE)).then_some(px as u16)
}

/// The vello_gpu scene for `scene` drawn at `scale`, or `None` when it is empty or
/// larger than vello_gpu allows. Images missing from `images` draw nothing.
pub fn encode(scene: &Scene, images: &ImageStore, scale: f32) -> Option<Encoded> {
    let size = scene.size();
    let mut out = vello_gpu::Scene::new(
        device_px(size.width, scale)?,
        device_px(size.height, scale)?,
    );
    let mut uploads: Vec<Upload> = Vec::new();
    let root = Affine::scale(f64::from(scale));
    let mut stack: Vec<(Affine, bool)> = Vec::new();
    for command in scene.commands() {
        let current = stack.last().map_or(root, |s| s.0);
        match command {
            Command::Push(g) => {
                let transform = current * affine(g.transform);
                let opacity = layer_opacity(g.opacity);
                let layer = opens_layer(g.clip.is_some(), opacity);
                if layer {
                    out.set_transform(transform);
                    let clip = g.clip.map(|c| kurbo_rect(c).to_path(TOLERANCE));
                    out.push_layer(clip.as_ref(), None, opacity, None, None);
                }
                stack.push((transform, layer));
            }
            Command::Pop => {
                if stack.pop().is_some_and(|s| s.1) {
                    out.pop_layer();
                }
            }
            Command::Draw(op) => {
                out.set_transform(current);
                match op {
                    DrawOp::Rect { rect, radius, fill } => {
                        out.set_paint(paint(brush(fill)));
                        out.fill_path(&rounded(*rect, *radius).to_path(TOLERANCE));
                    }
                    DrawOp::Stroke {
                        rect,
                        radius,
                        width,
                        color: c,
                    } => {
                        out.set_stroke(Stroke::new(f64::from(*width)));
                        out.set_paint(paint(color(*c).into()));
                        out.stroke_path(&rounded(*rect, *radius).to_path(TOLERANCE));
                    }
                    DrawOp::Image { rect, image } => {
                        let id = texture_id(*image);
                        if !uploads.iter().any(|u| u.id == id) {
                            let Some(u) = upload(*image, images) else {
                                continue;
                            };
                            uploads.push(u);
                        }
                        let u = uploads.iter().find(|u| u.id == id).expect("listed above");
                        out.set_paint(image_paint(id));
                        out.set_paint_transform(image_placement(*rect, u.width, u.height));
                        out.fill_path(&kurbo_rect(*rect).to_path(TOLERANCE));
                        out.reset_paint_transform();
                    }
                }
            }
        }
    }
    Some(Encoded {
        scene: out,
        images: uploads,
    })
}

/// The opacity a group's layer applies, or `None` when the group is fully opaque and
/// needs no opacity layer.
fn layer_opacity(opacity: f32) -> Option<f32> {
    (opacity < 1.0).then(|| opacity.clamp(0.0, 1.0))
}

/// Whether a group needs a layer: it clips, or it is translucent.
fn opens_layer(clips: bool, opacity: Option<f32>) -> bool {
    clips || opacity.is_some()
}

/// The paint for an uploaded image: the whole texture, nearest-neighbour like the CPU
/// reference renderer.
fn image_paint(id: TextureId) -> PaintType {
    PaintType::Image(ImageBrush {
        image: ImageSource::external_texture(id, TextureRegion::Full, true),
        sampler: ImageSampler {
            quality: ImageQuality::Low,
            ..ImageSampler::default()
        },
    })
}

fn paint(b: peniko::Brush) -> PaintType {
    match b {
        peniko::Brush::Solid(c) => PaintType::Solid(c),
        peniko::Brush::Gradient(g) => PaintType::Gradient(g),
        peniko::Brush::Image(_) => unreachable!("fills are solid or gradients"),
    }
}

/// The vello_gpu scene for the window's rectangles (premultiplied colours), or `None`
/// when the window is empty or larger than vello_gpu allows.
pub fn from_rects(rects: &[RectInstance], width: u32, height: u32) -> Option<Encoded> {
    let side = |v: u32| u16::try_from(v).ok().filter(|v| (1..=MAX_SIDE).contains(v));
    let mut out = vello_gpu::Scene::new(side(width)?, side(height)?);
    for r in rects {
        let [x, y, w, h] = r.rect;
        out.set_paint(PaintType::Solid(color(straight(r.color))));
        out.fill_path(&kurbo_rect(tessryn_types::Rect::new(x, y, w, h)).to_path(TOLERANCE));
    }
    Some(Encoded {
        scene: out,
        images: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessryn_scene::{Color, Image};
    use tessryn_types::{Rect, Size};

    fn store_with(px: Vec<u8>, w: u32, h: u32) -> (ImageStore, ImageId) {
        let mut images = ImageStore::new(1 << 12);
        let id = images.insert(Image::from_rgba8(w, h, px).unwrap()).unwrap();
        (images, id)
    }

    fn image_scene(ids: &[ImageId]) -> Scene {
        let mut b = Scene::builder(Size::new(8.0, 4.0));
        for id in ids {
            b.draw(DrawOp::Image {
                rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                image: *id,
            });
        }
        b.finish().unwrap()
    }

    #[test]
    fn opacity_layers_only_below_one() {
        assert_eq!(layer_opacity(1.0), None);
        assert_eq!(layer_opacity(2.0), None);
        assert_eq!(layer_opacity(0.5), Some(0.5));
        assert_eq!(layer_opacity(0.999), Some(0.999));
        assert_eq!(layer_opacity(-1.0), Some(0.0));
        assert_eq!(layer_opacity(f32::NAN), None);
        assert!(!opens_layer(false, None));
        assert!(opens_layer(true, None));
        assert!(opens_layer(false, Some(0.5)));
        assert!(opens_layer(true, Some(0.5)));
    }

    #[test]
    fn paints_keep_their_kind() {
        let red = peniko::Color::new([1.0, 0.0, 0.0, 1.0]);
        assert!(matches!(paint(red.into()), PaintType::Solid(c) if c == red));
        let g = brush(&tessryn_scene::Fill::Linear {
            start: tessryn_types::Point::new(0.0, 0.0),
            end: tessryn_types::Point::new(1.0, 0.0),
            stops: vec![(0.0, Color::BLACK), (1.0, Color::WHITE)],
        });
        assert!(matches!(paint(g), PaintType::Gradient(g) if g.stops.len() == 2));
        let PaintType::Image(img) = image_paint(TextureId(7)) else {
            panic!("an image paint");
        };
        assert_eq!(img.sampler.quality, ImageQuality::Low);
        assert!(matches!(
            img.image,
            ImageSource::ExternalTexture {
                id: TextureId(7),
                source_region: TextureRegion::Full,
                may_have_transparency: true,
            }
        ));
    }

    #[test]
    fn premultiplies_with_rounding() {
        assert_eq!(premultiply([200, 100, 0, 255]), [200, 100, 0, 255]);
        assert_eq!(premultiply([200, 100, 3, 0]), [0, 0, 0, 0]);
        // 255*128/255 = 128; 100*128/255 = 50.2 -> 50; 1*128/255 = 0.502 -> 1.
        assert_eq!(premultiply([255, 100, 1, 128]), [128, 50, 1, 128]);
        // 3*42/255 = 0.494 -> 0, the rounding edge from below.
        assert_eq!(premultiply([3, 0, 0, 42]), [0, 0, 0, 42]);
    }

    #[test]
    fn texture_ids_carry_index_and_generation() {
        let mut images = ImageStore::new(1 << 12);
        let a = images
            .insert(Image::from_rgba8(1, 1, vec![0; 4]).unwrap())
            .unwrap();
        let b = images
            .insert(Image::from_rgba8(1, 1, vec![0; 4]).unwrap())
            .unwrap();
        let raw = tessryn_types::ArenaId::raw(b);
        assert_eq!(
            texture_id(b).0,
            (u64::from(raw.generation()) << 32) | u64::from(raw.index())
        );
        assert_ne!(texture_id(a), texture_id(b));
        assert_ne!(raw.index(), 0, "the second slot");
        // A reused slot has a new generation, so a new handle.
        images.remove(a).unwrap();
        let c = images
            .insert(Image::from_rgba8(1, 1, vec![0; 4]).unwrap())
            .unwrap();
        let raw_c = tessryn_types::ArenaId::raw(c);
        assert_eq!(raw_c.index(), tessryn_types::ArenaId::raw(a).index());
        assert_ne!(raw_c.generation(), 0);
        assert_eq!(
            texture_id(c).0,
            (u64::from(raw_c.generation()) << 32) | u64::from(raw_c.index())
        );
        assert_ne!(texture_id(c), texture_id(a));
    }

    #[test]
    fn images_upload_once_premultiplied() {
        let (images, id) = store_with(vec![255, 100, 1, 128, 10, 20, 30, 255], 2, 1);
        let e = encode(&image_scene(&[id, id]), &images, 1.0).unwrap();
        assert_eq!(
            e.images,
            vec![Upload {
                id: texture_id(id),
                width: 2,
                height: 1,
                pixels: vec![128, 50, 1, 128, 10, 20, 30, 255],
            }]
        );
        assert_eq!((e.scene.width(), e.scene.height()), (8, 4));
    }

    #[test]
    fn rows_upload_in_order() {
        let px: Vec<u8> = (0..4u8).flat_map(|i| [i, i, i, 255]).collect();
        let (images, id) = store_with(px.clone(), 2, 2);
        let e = encode(&image_scene(&[id]), &images, 1.0).unwrap();
        assert_eq!(e.images[0].pixels, px);
        assert_eq!((e.images[0].width, e.images[0].height), (2, 2));
    }

    #[test]
    fn missing_images_draw_nothing() {
        let (_, id) = store_with(vec![0; 4], 1, 1);
        let e = encode(&image_scene(&[id]), &ImageStore::new(0), 1.0).unwrap();
        assert!(e.images.is_empty());
    }

    #[test]
    fn sizes_round_up_and_stay_in_range() {
        assert_eq!(device_px(10.2, 1.0), Some(11));
        assert_eq!(device_px(10.0, 2.0), Some(20));
        assert_eq!(device_px(0.0, 1.0), None);
        assert_eq!(device_px(0.5, 1.0), Some(1));
        assert_eq!(device_px(65532.0, 1.0), Some(65532));
        assert_eq!(device_px(65532.5, 1.0), None);
        assert_eq!(device_px(f32::NAN, 1.0), None);
        let mut b = Scene::builder(Size::new(4.0, 4.0));
        b.draw(DrawOp::Rect {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            radius: 0.0,
            fill: tessryn_scene::Fill::Solid(Color::BLACK),
        });
        let scene = b.finish().unwrap();
        let e = encode(&scene, &ImageStore::new(0), 2.5).unwrap();
        assert_eq!((e.scene.width(), e.scene.height()), (10, 10));
        assert!(encode(&scene, &ImageStore::new(0), 20000.0).is_none());
    }

    #[test]
    fn the_extras_scene_checks_its_size() {
        let e = Encoded::extras(3, (400, 800), 2.0).unwrap();
        assert_eq!((e.scene.width(), e.scene.height()), (400, 800));
        assert!(e.images.is_empty());
        assert!(Encoded::extras(0, (0, 10), 1.0).is_err());
        assert!(Encoded::extras(0, (10, 65533), 1.0).is_err());
        assert!(Encoded::extras(0, (70_000, 10), 1.0).is_err());
        assert!(Encoded::extras(0, (65532, 1), 1.0).is_ok());
    }

    #[test]
    fn window_scenes_check_their_size() {
        let r = [RectInstance {
            rect: [0.0, 0.0, 2.0, 2.0],
            color: [0.5, 0.0, 0.0, 0.5],
        }];
        let e = from_rects(&r, 3, 2).unwrap();
        assert_eq!((e.scene.width(), e.scene.height()), (3, 2));
        assert!(e.images.is_empty());
        assert!(from_rects(&r, 0, 2).is_none());
        assert!(from_rects(&r, 2, 0).is_none());
        assert!(from_rects(&r, 65533, 2).is_none());
        assert!(from_rects(&r, 65536, 2).is_none());
        assert!(from_rects(&r, 65532, 1).is_some());
    }
}

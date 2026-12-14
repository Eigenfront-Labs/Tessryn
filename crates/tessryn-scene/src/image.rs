use std::fmt;
use std::sync::Arc;

use tessryn_types::{Arena, ImageId};

/// Decoded image pixels: straight-alpha sRGB RGBA8, row by row.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
}

impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Image({}x{})", self.width, self.height)
    }
}

/// Why image data was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidImage(pub String);

impl fmt::Display for InvalidImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "image.invalid: {}", self.0)
    }
}

impl std::error::Error for InvalidImage {}

impl Image {
    /// An image from RGBA8 pixels. The data must be exactly `width * height * 4` bytes.
    pub fn from_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, InvalidImage> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4));
        if width == 0 || height == 0 || expected != Some(pixels.len()) {
            return Err(InvalidImage(format!(
                "{width}x{height} needs {expected:?} bytes, got {}",
                pixels.len()
            )));
        }
        Ok(Self {
            width,
            height,
            pixels: pixels.into(),
        })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Straight-alpha RGBA8 at a pixel.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y.min(self.height - 1) * self.width + x.min(self.width - 1)) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    /// Bytes held.
    pub fn byte_len(&self) -> usize {
        self.pixels.len()
    }
}

/// Image resources referred to by scenes. IDs carry a generation, so a scene that still
/// names a removed image gets an explicit error instead of whatever image reused the slot.
/// The store holds at most `max_bytes` of pixels.
#[derive(Debug)]
pub struct ImageStore {
    images: Arena<Image, ImageId>,
    bytes: usize,
    max_bytes: usize,
}

/// Why an image couldn't be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverBudget {
    /// Bytes requested.
    pub requested: usize,
    /// Bytes still free.
    pub available: usize,
}

impl fmt::Display for OverBudget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "image.over-budget: {} bytes requested, {} available",
            self.requested, self.available
        )
    }
}

impl std::error::Error for OverBudget {}

impl ImageStore {
    /// A store that holds up to `max_bytes` of pixels.
    pub fn new(max_bytes: usize) -> Self {
        Self {
            images: Arena::new(),
            bytes: 0,
            max_bytes,
        }
    }

    /// Adds an image, unless it would exceed the budget.
    pub fn insert(&mut self, image: Image) -> Result<ImageId, OverBudget> {
        let available = self.max_bytes - self.bytes;
        if image.byte_len() > available {
            return Err(OverBudget {
                requested: image.byte_len(),
                available,
            });
        }
        self.bytes += image.byte_len();
        Ok(self.images.insert(image))
    }

    /// Removes an image. Its ID never finds another image.
    pub fn remove(&mut self, id: ImageId) -> Option<Image> {
        let image = self.images.remove(id)?;
        self.bytes -= image.byte_len();
        Some(image)
    }

    /// The image, if the ID is still live.
    pub fn get(&self, id: ImageId) -> Option<&Image> {
        self.images.get(id)
    }

    /// Whether the ID is still live.
    pub fn contains(&self, id: ImageId) -> bool {
        self.images.contains(id)
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

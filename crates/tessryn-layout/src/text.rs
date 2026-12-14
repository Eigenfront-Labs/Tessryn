use tessryn_types::Size;

/// The text properties layout needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Font size in logical units.
    pub size: f32,
    /// Line height as a multiple of the font size.
    pub line_height: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 16.0,
            line_height: 1.25,
        }
    }
}

/// A measured block of text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMetrics {
    /// The block's size.
    pub size: Size,
    /// Distance from the top to the first line's baseline.
    pub baseline: f32,
    /// Number of lines after wrapping.
    pub lines: usize,
}

/// Measures text for layout. Real shaping (bidi, fallback fonts, grapheme-aware
/// breaking) comes from the text service in B09; layout only needs this interface, so
/// layout stays deterministic and free of font I/O.
pub trait TextMeasurer {
    /// Measures `text`, wrapping at `max_width` (which may be infinite).
    fn measure(&self, text: &str, style: TextStyle, max_width: f32) -> TextMetrics;
}

/// A deterministic measurer for tests and headless runs: every character has the same
/// advance, and lines wrap at spaces. It is not a text engine: it counts `char`s, not
/// grapheme clusters, and ignores scripts and fonts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedAdvance {
    /// Advance per character as a multiple of the font size.
    pub advance: f32,
}

impl Default for FixedAdvance {
    fn default() -> Self {
        Self { advance: 0.5 }
    }
}

impl TextMeasurer for FixedAdvance {
    fn measure(&self, text: &str, style: TextStyle, max_width: f32) -> TextMetrics {
        let char_w = self.advance * style.size;
        let line_h = style.line_height * style.size;
        let width_of = |s: &str| s.chars().count() as f32 * char_w;
        let mut lines: Vec<f32> = Vec::new();
        for paragraph in text.split('\n') {
            let mut current = 0.0_f32;
            let mut started = false;
            for word in paragraph.split(' ') {
                let w = width_of(word);
                let with_space = if started { current + char_w + w } else { w };
                if started && with_space > max_width {
                    lines.push(current);
                    current = w;
                } else {
                    current = with_space;
                }
                started = true;
            }
            lines.push(current);
        }
        let width = lines.iter().copied().fold(0.0, f32::max);
        TextMetrics {
            size: Size::new(width, lines.len() as f32 * line_h),
            baseline: line_h * 0.8,
            lines: lines.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_advance_wraps_at_spaces() {
        let m = FixedAdvance::default();
        let style = TextStyle {
            size: 10.0,
            line_height: 1.0,
        };
        let one = m.measure("Buy milk", style, f32::INFINITY);
        assert_eq!((one.size, one.lines), (Size::new(40.0, 10.0), 1));
        let wrapped = m.measure("Buy milk", style, 25.0);
        assert_eq!((wrapped.size, wrapped.lines), (Size::new(20.0, 20.0), 2));
        let breaks = m.measure("a\nbc", style, f32::INFINITY);
        assert_eq!((breaks.size, breaks.lines), (Size::new(10.0, 20.0), 2));
    }
}

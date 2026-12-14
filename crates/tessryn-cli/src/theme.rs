//! The CLI's look: brand colours, status symbols and a few layout helpers.
//!
//! Colours come from the website's tokens (`web/app/globals.css`): rust for the
//! wordmark, the lifted teal for headings and muted grey for secondary text, plus status
//! colours that stay readable on dark and light terminals. Every status also has its own
//! symbol, so output reads the same without colour.
//!
//! Colour is on only when stdout is a terminal, `NO_COLOR` is unset and `TERM` isn't
//! `dumb`, unless `--color always` or `--color never` says otherwise. 24-bit colour is
//! used when `COLORTERM` says the terminal supports it; otherwise the nearest of the
//! 256 standard colours.

use std::fmt::Write as _;

/// An RGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// The palette.
pub mod palette {
    use super::Rgb;
    /// The wordmark: brand rust.
    pub const BRAND: Rgb = Rgb(0xc0, 0x59, 0x2c);
    /// Headings and IDs: brand teal, lifted for dark backgrounds.
    pub const HEADING: Rgb = Rgb(0x2b, 0x7c, 0x86);
    /// Secondary text.
    pub const MUTED: Rgb = Rgb(0x7f, 0x95, 0x92);
    /// Pass and ok.
    pub const PASS: Rgb = Rgb(0x3f, 0xa3, 0x7c);
    /// Fail and error.
    pub const FAIL: Rgb = Rgb(0xd9, 0x4f, 0x4f);
    /// Blocked and warnings.
    pub const BLOCKED: Rgb = Rgb(0xe2, 0xa0, 0x4a);
    /// Not run.
    pub const NOT_RUN: Rgb = Rgb(0x8a, 0x9a, 0xa8);
    /// Commands to copy, such as fixes.
    pub const COMMAND: Rgb = Rgb(0xf0, 0xb9, 0x87);
}

/// How to write colour, if at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// Plain text.
    Never,
    /// The 256 standard colours.
    Ansi256,
    /// 24-bit colour.
    TrueColor,
}

/// Decides the colour mode. `flag` is the `--color` value, if given.
pub fn color_mode(
    flag: Option<&str>,
    stdout_is_terminal: bool,
    no_color: Option<&str>,
    term: Option<&str>,
    colorterm: Option<&str>,
) -> Result<ColorMode, String> {
    let rich = if matches!(colorterm, Some("truecolor" | "24bit")) {
        ColorMode::TrueColor
    } else {
        ColorMode::Ansi256
    };
    match flag {
        Some("always") => Ok(rich),
        Some("never") => Ok(ColorMode::Never),
        Some("auto") | None => {
            let disabled = no_color.is_some_and(|v| !v.is_empty()) || term == Some("dumb");
            Ok(if stdout_is_terminal && !disabled {
                rich
            } else {
                ColorMode::Never
            })
        }
        Some(other) => Err(format!(
            "--color takes auto, always or never, not {other:?}"
        )),
    }
}

/// The nearest colour in the 256-colour cube.
fn to_256(Rgb(r, g, b): Rgb) -> u8 {
    let level = |v: u8| -> u8 {
        if v < 48 {
            0
        } else if v < 115 {
            1
        } else {
            (v - 35) / 40
        }
    };
    16 + 36 * level(r) + 6 * level(g) + level(b)
}

/// A status as the CLI shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Passed or fine.
    Pass,
    /// Failed or an error.
    Fail,
    /// Couldn't run.
    Blocked,
    /// Didn't run.
    NotRun,
    /// A warning.
    Warn,
}

impl Mark {
    /// Its symbol.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Pass => "✓",
            Self::Fail => "✗",
            Self::Blocked => "◐",
            Self::NotRun => "○",
            Self::Warn => "!",
        }
    }

    /// Its word.
    pub fn word(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Blocked => "blocked",
            Self::NotRun => "not run",
            Self::Warn => "warning",
        }
    }

    /// Its colour.
    pub fn color(self) -> Rgb {
        match self {
            Self::Pass => palette::PASS,
            Self::Fail => palette::FAIL,
            Self::Blocked | Self::Warn => palette::BLOCKED,
            Self::NotRun => palette::NOT_RUN,
        }
    }
}

/// Writes styled text into a string.
#[derive(Debug, Clone)]
pub struct Painter {
    mode: ColorMode,
    out: String,
}

impl Painter {
    /// An empty buffer.
    pub fn new(mode: ColorMode) -> Self {
        Self {
            mode,
            out: String::new(),
        }
    }

    /// The text written so far.
    pub fn finish(self) -> String {
        self.out
    }

    fn style(&self, color: Option<Rgb>, bold: bool, text: &str) -> String {
        if self.mode == ColorMode::Never || text.is_empty() {
            return text.to_owned();
        }
        let mut codes = Vec::new();
        if bold {
            codes.push("1".to_owned());
        }
        if let Some(c) = color {
            codes.push(match self.mode {
                ColorMode::TrueColor => format!("38;2;{};{};{}", c.0, c.1, c.2),
                _ => format!("38;5;{}", to_256(c)),
            });
        }
        if codes.is_empty() {
            return text.to_owned();
        }
        format!("\x1b[{}m{text}\x1b[0m", codes.join(";"))
    }

    /// Plain text.
    pub fn text(&mut self, s: &str) -> &mut Self {
        self.out.push_str(s);
        self
    }

    /// Coloured text.
    pub fn color(&mut self, c: Rgb, s: &str) -> &mut Self {
        let styled = self.style(Some(c), false, s);
        self.out.push_str(&styled);
        self
    }

    /// Bold coloured text.
    pub fn bold(&mut self, c: Rgb, s: &str) -> &mut Self {
        let styled = self.style(Some(c), true, s);
        self.out.push_str(&styled);
        self
    }

    /// Bold text in the terminal's own colour.
    pub fn strong(&mut self, s: &str) -> &mut Self {
        let styled = self.style(None, true, s);
        self.out.push_str(&styled);
        self
    }

    /// Secondary text.
    pub fn muted(&mut self, s: &str) -> &mut Self {
        self.color(palette::MUTED, s)
    }

    /// A status symbol in its colour.
    pub fn mark(&mut self, m: Mark) -> &mut Self {
        self.bold(m.color(), m.symbol())
    }

    /// Text padded to `width` characters, then coloured.
    pub fn padded(&mut self, c: Option<Rgb>, s: &str, width: usize) -> &mut Self {
        let pad = width.saturating_sub(s.chars().count());
        let styled = self.style(c, false, s);
        let _ = write!(self.out, "{styled}{}", " ".repeat(pad));
        self
    }

    /// A line break.
    pub fn nl(&mut self) -> &mut Self {
        self.out.push('\n');
        self
    }

    /// The command header: the wordmark, the command, and context on the right.
    pub fn header(&mut self, command: &str, context: &str) -> &mut Self {
        let left = 2 + "tessryn".len() + 3 + command.len();
        let gap = 72usize
            .saturating_sub(left + context.chars().count())
            .max(2);
        self.nl()
            .text("  ")
            .bold(palette::BRAND, "tessryn")
            .muted(" › ")
            .strong(command);
        self.text(&" ".repeat(gap)).muted(context).nl().nl()
    }

    /// A section heading.
    pub fn section(&mut self, title: &str) -> &mut Self {
        self.text("  ").bold(palette::HEADING, title).nl()
    }

    /// A thin rule.
    pub fn rule(&mut self) -> &mut Self {
        self.text("  ").muted(&"─".repeat(68)).nl()
    }

    /// The closing status line: a symbol, a word and a summary.
    pub fn verdict(&mut self, m: Mark, word: &str, summary: &str) -> &mut Self {
        self.nl()
            .text("  ")
            .mark(m)
            .text(" ")
            .bold(m.color(), word)
            .text("  ")
            .text(summary)
            .nl()
    }

    /// A proportion bar, such as passed out of total.
    pub fn bar(&mut self, parts: &[(Mark, usize)], width: usize) -> &mut Self {
        let total: usize = parts.iter().map(|p| p.1).sum();
        if total == 0 {
            return self;
        }
        let mut used = 0;
        for (i, (m, n)) in parts.iter().enumerate() {
            let cells = if i + 1 == parts.len() {
                width - used
            } else {
                n * width / total
            };
            used += cells;
            let glyph = if *m == Mark::Pass { "█" } else { "▒" };
            self.color(m.color(), &glyph.repeat(cells));
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_is_off_unless_a_terminal_wants_it() {
        let auto = |tty, no_color, term| color_mode(None, tty, no_color, term, None).unwrap();
        assert_eq!(auto(true, None, Some("xterm-256color")), ColorMode::Ansi256);
        assert_eq!(
            auto(false, None, Some("xterm-256color")),
            ColorMode::Never,
            "piped"
        );
        assert_eq!(auto(true, Some("1"), None), ColorMode::Never, "NO_COLOR");
        assert_eq!(
            auto(true, Some(""), None),
            ColorMode::Ansi256,
            "an empty NO_COLOR is unset"
        );
        assert_eq!(auto(true, None, Some("dumb")), ColorMode::Never);
        assert_eq!(
            color_mode(Some("always"), false, Some("1"), None, Some("truecolor")).unwrap(),
            ColorMode::TrueColor
        );
        assert_eq!(
            color_mode(Some("never"), true, None, None, None).unwrap(),
            ColorMode::Never
        );
        assert!(color_mode(Some("sometimes"), true, None, None, None).is_err());
    }

    #[test]
    fn plain_mode_writes_no_escapes_and_colour_mode_resets() {
        let mut p = Painter::new(ColorMode::Never);
        p.header("doctor", "abc")
            .mark(Mark::Fail)
            .bar(&[(Mark::Pass, 3), (Mark::Fail, 1)], 8);
        let plain = p.finish();
        assert!(!plain.contains('\x1b'));
        assert!(
            plain.contains("tessryn › doctor") && plain.contains("✗") && plain.contains("██████▒▒")
        );

        let mut p = Painter::new(ColorMode::TrueColor);
        p.bold(palette::BRAND, "tessryn");
        assert_eq!(p.finish(), "\x1b[1;38;2;192;89;44mtessryn\x1b[0m");
        let mut p = Painter::new(ColorMode::Ansi256);
        p.color(palette::PASS, "ok");
        assert_eq!(p.finish(), "\x1b[38;5;72mok\x1b[0m");
        let mut p = Painter::new(ColorMode::TrueColor);
        p.padded(None, "rustc", 7);
        assert_eq!(p.finish(), "rustc  ", "no empty escape for unstyled text");
    }

    fn plain(draw: impl FnOnce(&mut Painter)) -> String {
        let mut p = Painter::new(ColorMode::Never);
        draw(&mut p);
        p.finish()
    }

    #[test]
    fn bars_split_the_width_by_share_and_give_the_rest_to_the_last_part() {
        assert_eq!(
            plain(|p| {
                p.bar(&[(Mark::Pass, 3), (Mark::Fail, 1)], 8);
            }),
            "██████▒▒"
        );
        assert_eq!(
            plain(|p| {
                p.bar(&[(Mark::Pass, 1), (Mark::Fail, 1), (Mark::Blocked, 1)], 10);
            }),
            "███▒▒▒▒▒▒▒",
            "3 + 3, and the last part takes the 4 left over"
        );
        assert_eq!(
            plain(|p| {
                p.bar(&[(Mark::Pass, 0)], 8);
            }),
            "",
            "nothing to show"
        );
    }

    #[test]
    fn the_header_puts_the_context_at_column_72() {
        let text = plain(|p| {
            p.header("doctor", "abc");
        });
        let line = text.lines().nth(1).unwrap();
        assert!(
            line.starts_with("  tessryn › doctor") && line.ends_with("abc"),
            "{line:?}"
        );
        assert_eq!(line.chars().count(), 72, "{line:?}");
        let long = "x".repeat(80);
        let text = plain(|p| {
            p.header("verify", &long);
        });
        assert!(
            text.contains(&format!("verify  {long}")),
            "at least two spaces before a long context"
        );
    }

    #[test]
    fn colours_map_to_the_nearest_cube_level() {
        assert_eq!(to_256(Rgb(0, 0, 0)), 16);
        assert_eq!(to_256(Rgb(255, 255, 255)), 231);
        assert_eq!(
            to_256(Rgb(47, 48, 114)),
            16 + 6 + 1,
            "47 is level 0, 48 and 114 level 1"
        );
        assert_eq!(to_256(Rgb(115, 0, 0)), 16 + 36 * 2, "115 is level 2");
    }

    #[test]
    fn every_mark_has_a_word() {
        let marks = [
            Mark::Pass,
            Mark::Fail,
            Mark::Blocked,
            Mark::NotRun,
            Mark::Warn,
        ];
        assert_eq!(
            marks.map(Mark::word),
            ["pass", "fail", "blocked", "not run", "warning"]
        );
    }
}

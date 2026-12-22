// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! A grid of cells and how it gets to the terminal: only what changed
//! since the last frame is written.

use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

// The colours of PinkStarOS, on ink.
pub const INK: Rgb = Rgb(0x0B, 0x0B, 0x0F);
pub const PANEL: Rgb = Rgb(0x1B, 0x1B, 0x24);
pub const LINE: Rgb = Rgb(0x4A, 0x4A, 0x58);
pub const DIM: Rgb = Rgb(0xA6, 0xA6, 0xB4);
pub const TEXT: Rgb = Rgb(0xF2, 0xF2, 0xF5);
pub const PINK: Rgb = Rgb(0xFF, 0x3D, 0x81);
pub const LIGHT: Rgb = Rgb(0xFF, 0xC4, 0xD3);
pub const WINE: Rgb = Rgb(0x7A, 0x15, 0x35);
pub const GREEN: Rgb = Rgb(0x5E, 0xD0, 0x8A);
pub const AMBER: Rgb = Rgb(0xFF, 0xB8, 0x4D);
pub const RED: Rgb = Rgb(0xFF, 0x5C, 0x5C);

/// The 16 colours a Linux console gets while the installer runs. Only the
/// first eight work as a background, so those the logos need come first.
const CONSOLE: [Rgb; 16] = [
    INK,
    PINK,
    PANEL,
    DIM,
    Rgb(0x4F, 0x2B, 0xD6),
    WINE,
    Rgb(0x17, 0xA9, 0xE0),
    TEXT,
    LINE,
    RED,
    GREEN,
    Rgb(0xC1, 0x3A, 0x5C),
    Rgb(0x8F, 0x6B, 0xFF),
    LIGHT,
    Rgb(0x70, 0x70, 0x7E),
    AMBER,
];

/// What xterm makes of the same numbers, for 16 colour terminals whose
/// palette is not ours to change.
const ANSI: [Rgb; 16] = [
    Rgb(0, 0, 0),
    Rgb(205, 0, 0),
    Rgb(0, 205, 0),
    Rgb(205, 205, 0),
    Rgb(0, 0, 238),
    Rgb(205, 0, 205),
    Rgb(0, 205, 205),
    Rgb(229, 229, 229),
    Rgb(127, 127, 127),
    Rgb(255, 0, 0),
    Rgb(0, 255, 0),
    Rgb(255, 255, 0),
    Rgb(92, 92, 255),
    Rgb(255, 0, 255),
    Rgb(0, 255, 255),
    Rgb(255, 255, 255),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Full,
    Indexed,
    Console,
    Ansi,
}

impl Depth {
    pub fn detect(term: &str, colorterm: &str) -> Self {
        if term == "linux" {
            Self::Console
        } else if matches!(colorterm, "truecolor" | "24bit") {
            Self::Full
        } else if term.contains("256color") {
            Self::Indexed
        } else {
            Self::Ansi
        }
    }

    pub fn palette(self) -> Option<&'static [Rgb; 16]> {
        match self {
            Self::Full | Self::Indexed => None,
            Self::Console => Some(&CONSOLE),
            Self::Ansi => Some(&ANSI),
        }
    }

    /// Written once at the start and at the end.
    pub fn setup(self) -> String {
        let mut s = String::new();
        if self == Self::Console {
            for (i, c) in CONSOLE.iter().enumerate() {
                let _ = write!(s, "\x1b]P{i:X}{:02x}{:02x}{:02x}", c.0, c.1, c.2);
            }
        }
        s
    }

    pub fn teardown(self) -> &'static str {
        if self == Self::Console {
            "\x1b]R"
        } else {
            ""
        }
    }

    fn color(self, c: Rgb, background: bool, out: &mut String) {
        let _ = match self {
            Self::Full => write!(
                out,
                "\x1b[{};2;{};{};{}m",
                if background { 48 } else { 38 },
                c.0,
                c.1,
                c.2
            ),
            Self::Indexed => write!(
                out,
                "\x1b[{};5;{}m",
                if background { 48 } else { 38 },
                indexed(c)
            ),
            Self::Console | Self::Ansi => {
                let table = if self == Self::Console {
                    &CONSOLE
                } else {
                    &ANSI
                };
                let n = nearest(c, &table[..if background { 8 } else { 16 }]);
                match (background, n) {
                    (true, n) => write!(out, "\x1b[{}m", 40 + n),
                    // The console has bright colours only through "bold".
                    (false, n) if self == Self::Console => {
                        write!(out, "\x1b[{};{}m", if n >= 8 { 1 } else { 22 }, 30 + n % 8)
                    }
                    (false, n) if n >= 8 => write!(out, "\x1b[{}m", 82 + n),
                    (false, n) => write!(out, "\x1b[{}m", 30 + n),
                }
            }
        };
    }
}

fn distance(a: Rgb, b: Rgb) -> i32 {
    let d = |x: u8, y: u8| i32::from(x) - i32::from(y);
    let (r, g, b) = (d(a.0, b.0), d(a.1, b.1), d(a.2, b.2));
    // The eye is most sensitive to green.
    3 * r * r + 6 * g * g + 2 * b * b
}

/// How wrong `b` looks in place of `a` in a picture. A grey that turns blue
/// is worse than one that is too dark.
fn mistake(a: Rgb, b: Rgb) -> i32 {
    let d = |f: fn(Rgb) -> i32| (f(a) - f(b)).pow(2);
    let red = d(|c| i32::from(c.0) - i32::from(c.1));
    let blue = d(|c| i32::from(c.2) - i32::from(c.1));
    distance(a, b) + 4 * (red + blue)
}

/// The cell that shows two pixels best, one above the other, with the few
/// colours of a console.
pub fn halves(palette: &[Rgb; 16], top: Rgb, bottom: Rgb) -> (char, Style) {
    let mut best = (i32::MAX, ' ', style(INK, INK));
    for bg in &palette[..8] {
        for fg in palette {
            for (ch, a, b) in [('█', fg, fg), ('▀', fg, bg), ('▄', bg, fg)] {
                let m = mistake(top, *a) + mistake(bottom, *b);
                if m < best.0 {
                    best = (m, ch, style(*fg, *bg));
                }
            }
        }
    }
    (best.1, best.2)
}

fn nearest(c: Rgb, table: &[Rgb]) -> usize {
    (0..table.len())
        .min_by_key(|i| distance(c, table[*i]))
        .unwrap_or(0)
}

/// Colour cube and grey ramp of xterm.
fn indexed(c: Rgb) -> usize {
    let step = |v: u8| {
        if v < 48 {
            0
        } else if v < 115 {
            1
        } else {
            (usize::from(v) - 35) / 40
        }
    };
    let level = |i: usize| if i == 0 { 0 } else { (55 + 40 * i) as u8 };
    let (r, g, b) = (step(c.0), step(c.1), step(c.2));
    let cube = Rgb(level(r), level(g), level(b));
    let grey = ((u32::from(c.0) + u32::from(c.1) + u32::from(c.2)) / 3).saturating_sub(3) / 10;
    let grey = grey.min(23) as usize;
    let v = (8 + 10 * grey) as u8;
    if distance(c, Rgb(v, v, v)) < distance(c, cube) {
        232 + grey
    } else {
        16 + 36 * r + 6 * g + b
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
}

pub const fn style(fg: Rgb, bg: Rgb) -> Style {
    Style {
        fg,
        bg,
        bold: false,
    }
}

impl Style {
    pub const fn bold(self) -> Self {
        Self { bold: true, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub style: Style,
}

const EMPTY: Cell = Cell {
    ch: ' ',
    style: style(TEXT, INK),
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub w: usize,
    pub h: usize,
    cells: Vec<Cell>,
    pub cursor: Option<(usize, usize)>,
    /// Where there are only 16 colours, pictures choose from them.
    pub palette: Option<&'static [Rgb; 16]>,
}

impl Screen {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cells: vec![EMPTY; w * h],
            cursor: None,
            palette: None,
        }
    }

    pub fn put(&mut self, x: usize, y: usize, ch: char, style: Style) {
        if x < self.w && y < self.h {
            // Every character of the installer is one cell wide. Anything
            // else, say from a disk label, would shift the line.
            let ch = if one_cell(ch) { ch } else { '?' };
            self.cells[y * self.w + x] = Cell { ch, style };
        }
    }

    /// Returns the column after the text. Cut at `max` cells.
    pub fn text(&mut self, x: usize, y: usize, max: usize, text: &str, style: Style) -> usize {
        let n = text.chars().count();
        let mut at = x;
        for (i, ch) in text.chars().take(max).enumerate() {
            let ch = if n > max && i + 1 == max { '…' } else { ch };
            self.put(at, y, ch, style);
            at += 1;
        }
        at
    }

    pub fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, style: Style) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                self.put(xx, yy, ' ', style);
            }
        }
    }

    pub fn at(&self, x: usize, y: usize) -> Cell {
        self.cells.get(y * self.w + x).copied().unwrap_or(EMPTY)
    }

    /// The text of one line, for tests.
    #[cfg(test)]
    pub fn line(&self, y: usize) -> String {
        (0..self.w)
            .map(|x| self.at(x, y).ch)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    /// Escape sequences that turn `old` into this screen.
    pub fn diff(&self, old: Option<&Screen>, depth: Depth) -> String {
        let old = old.filter(|o| o.w == self.w && o.h == self.h);
        let mut out = String::from("\x1b[?25l");
        if old.is_none() {
            out.push_str("\x1b[0m\x1b[2J");
        }
        let mut now: Option<Style> = None;
        for y in 0..self.h {
            let mut at = usize::MAX;
            for x in 0..self.w {
                let c = self.at(x, y);
                if old.is_some_and(|o| o.at(x, y) == c) {
                    continue;
                }
                // The very last cell would scroll some terminals.
                if x + 1 == self.w && y + 1 == self.h {
                    continue;
                }
                if at != x {
                    let _ = write!(out, "\x1b[{};{}H", y + 1, x + 1);
                }
                if now != Some(c.style) {
                    out.push_str("\x1b[0m");
                    if c.style.bold && depth != Depth::Console {
                        out.push_str("\x1b[1m");
                    }
                    depth.color(c.style.fg, false, &mut out);
                    depth.color(c.style.bg, true, &mut out);
                    now = Some(c.style);
                }
                out.push(c.ch);
                at = x + 1;
            }
        }
        if let Some((x, y)) = self.cursor {
            let _ = write!(out, "\x1b[{};{}H\x1b[?25h", y + 1, x + 1);
        }
        out
    }
}

fn one_cell(c: char) -> bool {
    let n = c as u32;
    !(c.is_control()
        || (0x300..0x370).contains(&n)
        || (0x1100..0x1160).contains(&n)
        || (0x200B..0x2010).contains(&n)
        || (0x2E80..0xD7FF).contains(&n)
        || (0xF900..0xFE70).contains(&n)
        || (0xFF00..0xFF61).contains(&n)
        || n >= 0x1F000)
}

/// Breaks at spaces; words longer than a line are cut.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for par in text.split('\n') {
        let mut line = String::new();
        let mut n = 0;
        for word in par.split(' ') {
            let mut word: Vec<char> = word.chars().collect();
            if n > 0 && n + 1 + word.len() > width {
                out.push(std::mem::take(&mut line));
                n = 0;
            }
            while word.len() > width {
                let rest = word.split_off(width);
                out.push(word.into_iter().collect());
                word = rest;
            }
            if n > 0 {
                line.push(' ');
                n += 1;
            }
            n += word.len();
            line.extend(word);
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_words() {
        assert_eq!(wrap("eins zwei drei", 9), ["eins zwei", "drei"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 10), [""]);
    }

    #[test]
    fn only_changes_are_written() {
        let mut a = Screen::new(20, 3);
        a.text(0, 0, 20, "Hallo", style(TEXT, INK));
        let mut b = a.clone();
        assert!(!b.diff(Some(&a), Depth::Full).contains('H'));
        b.put(4, 0, 'u', style(TEXT, INK));
        let d = b.diff(Some(&a), Depth::Full);
        assert!(d.contains("\x1b[1;5H") && d.ends_with('u'), "{d:?}");
        assert!(a.diff(None, Depth::Full).contains("Hallo"));
    }

    #[test]
    fn colours_for_every_terminal() {
        assert_eq!(Depth::detect("linux", ""), Depth::Console);
        assert_eq!(Depth::detect("xterm-256color", "truecolor"), Depth::Full);
        assert_eq!(Depth::detect("xterm-256color", ""), Depth::Indexed);
        assert_eq!(Depth::detect("vt100", ""), Depth::Ansi);
        assert_eq!(nearest(PINK, &CONSOLE), 1);
        assert_eq!(indexed(Rgb(255, 255, 255)), 231);
        assert_eq!(indexed(Rgb(0, 0, 0)), 16);
        let mut s = String::new();
        Depth::Console.color(DIM, false, &mut s);
        assert_eq!(s, "\x1b[22;33m");
    }

    #[test]
    fn strange_characters_do_not_shift_the_line() {
        let mut s = Screen::new(10, 1);
        s.text(0, 0, 10, "a日\u{301}b", style(TEXT, INK));
        assert_eq!(s.line(0), "a??b");
        s.text(0, 0, 4, "abcdefgh", style(TEXT, INK));
        assert_eq!(s.line(0), "abc…");
    }
}

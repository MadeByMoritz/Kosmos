// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Logos out of half blocks: every cell shows two pixels, one above the
//! other.

use crate::screen::{halves, style, Rgb, Screen, INK, PINK};

pub struct Picture {
    w: usize,
    h: usize,
    /// RGB over ink, already blended.
    px: Vec<[f32; 3]>,
    /// The line below the name. Too fine for blocks, so it is set as text.
    line: &'static str,
}

impl Picture {
    pub fn decode(png: &[u8]) -> Option<Self> {
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .ok()?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
            return None;
        }
        let ground = [INK.0, INK.1, INK.2].map(f32::from);
        let px = buf[..info.buffer_size()]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let a = f32::from(p[3]) / 255.0;
                [0, 1, 2].map(|i| f32::from(p[i]) * a + ground[i] * (1.0 - a))
            })
            .collect();
        Some(Self {
            w: info.width as usize,
            h: info.height as usize,
            px,
            line: "",
        })
    }

    /// Cuts the picture off at `h` pixels and puts text there instead.
    pub fn with_line(mut self, h: usize, line: &'static str) -> Self {
        self.h = h.min(self.h);
        self.line = line;
        self
    }

    /// Lines the picture takes at `cols` columns.
    pub fn rows(&self, cols: usize) -> usize {
        (self.h * cols).div_ceil(self.w * 2).max(1) + usize::from(!self.line.is_empty())
    }

    /// Columns for at most `cols` by `rows` cells.
    pub fn fit(&self, cols: usize, rows: usize) -> usize {
        let rows = rows - usize::from(!self.line.is_empty() && rows > 1);
        cols.min(rows * 2 * self.w / self.h)
    }

    /// Mean colour of an area of the picture.
    fn mean(&self, x0: f32, x1: f32, y0: f32, y1: f32) -> Rgb {
        let (a, b) = (x0 as usize, (x1.ceil() as usize).min(self.w));
        let (c, d) = (y0 as usize, (y1.ceil() as usize).min(self.h));
        let mut sum = [0f32; 3];
        let mut n = 0f32;
        for y in c..d {
            // Pixels on the edge count as far as they are covered.
            let wy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).max(0.0);
            for x in a..b {
                let w = wy * (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0);
                for (s, v) in sum.iter_mut().zip(self.px[y * self.w + x]) {
                    *s += v * w;
                }
                n += w;
            }
        }
        if n <= 0.0 {
            return INK;
        }
        let v = sum.map(|s| (s / n).round().clamp(0.0, 255.0) as u8);
        Rgb(v[0], v[1], v[2])
    }

    pub fn draw(&self, s: &mut Screen, x: usize, y: usize, cols: usize) {
        let step = self.w as f32 / cols as f32;
        let lines = self.rows(cols) - usize::from(!self.line.is_empty());
        let n = self.line.chars().count();
        if n <= cols {
            s.text(
                x + (cols - n) / 2,
                y + lines,
                n,
                self.line,
                style(PINK, INK).bold(),
            );
        }
        for row in 0..lines {
            for col in 0..cols {
                let (x0, x1) = (col as f32 * step, (col + 1) as f32 * step);
                let half = |i: usize| {
                    let top = (row * 2 + i) as f32 * step;
                    self.mean(x0, x1, top, top + step)
                };
                let (top, bottom) = (half(0), half(1));
                if let Some(p) = s.palette {
                    let (ch, style) = halves(p, top, bottom);
                    s.put(x + col, y + row, ch, style);
                } else if top == bottom {
                    s.put(x + col, y + row, ' ', style(top, top));
                } else if bottom == INK {
                    s.put(x + col, y + row, '▀', style(top, INK));
                } else {
                    s.put(x + col, y + row, '▄', style(bottom, top));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kosmos_core::slides::Brand;
    use kosmos_wizard::art;

    /// On the console the name is white, grey and pink, without the blue
    /// and orange the other logos need.
    #[test]
    fn the_console_keeps_the_hues() {
        let p = Picture::decode(art::logo(Brand::PinkStarOs, true)).unwrap_or_else(|| panic!());
        let mut s = Screen::new(80, 24);
        s.palette = crate::screen::Depth::Console.palette();
        let cols = p.fit(60, 12);
        p.draw(&mut s, 0, 0, cols);
        for y in 0..24 {
            for x in 0..80 {
                for c in [s.at(x, y).style.fg, s.at(x, y).style.bg] {
                    assert!(c.2 <= c.0.saturating_add(20), "{c:?} at {x},{y}");
                    assert_ne!(c, crate::screen::AMBER);
                }
            }
        }
    }

    #[test]
    fn every_logo_can_be_drawn() {
        for b in [Brand::PinkStarOs, Brand::MoritzLabs, Brand::MadeByMoritz] {
            let p = Picture::decode(art::logo(b, true)).unwrap_or_else(|| panic!("{b:?}"));
            let cols = p.fit(60, 12);
            assert!(cols > 20 && p.rows(cols) <= 13);
            let mut s = Screen::new(80, 24);
            p.draw(&mut s, 0, 0, cols);
            let drawn = (0..24).any(|y| s.line(y).contains(['▀', '▄']));
            assert!(drawn, "{b:?}");
        }
    }
}

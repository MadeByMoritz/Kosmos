// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What the installer needs beyond Orbit Kit: the steps at the side,
//! options with an explanation, coloured notes, the logos and the slides.

use std::sync::Arc;
use std::time::{Duration, Instant};

use kosmos_core::slides::{Brand, Slide};
use kosmos_wizard::{art, Tone};
use orbit_i18n::tr;
use orbit_kit::anim::Anim;
use orbit_kit::event::{Keysym, MouseButton};
use orbit_kit::geom::{Point, Rect, Size};
use orbit_kit::painter::{Align, Fill, Painter};
use orbit_kit::speech::{on_off, Speech};
use orbit_kit::text::FontSpec;
use orbit_kit::theme::{PlasticKind, Rgba, Theme, VisualState};
use orbit_kit::tiny_skia::Pixmap;
use orbit_kit::widget::{PaintCx, Response};
use orbit_kit::widgets::label::wrap;
use orbit_kit::{ActionKind, Cx, Widget, WidgetEvent};

const GREEN: Rgba = Rgba::rgb(0x5E, 0xD0, 0x8A);
const AMBER: Rgba = Rgba::rgb(0xFF, 0xB8, 0x4D);
const RED: Rgba = Rgba::rgb(0xFF, 0x5C, 0x5C);

fn tone(theme: &Theme, t: Tone) -> Rgba {
    match t {
        Tone::Plain => theme.palette.text,
        Tone::Dim => theme.palette.text_dim,
        Tone::Good => GREEN,
        Tone::Warning => AMBER,
        Tone::Danger => RED,
    }
}

fn width_or(avail: Size, fallback: f32) -> f32 {
    if avail.w.is_finite() {
        avail.w
    } else {
        fallback
    }
}

/// Keeps its child readable on wide screens.
pub struct Narrow(pub f32);

impl Widget for Narrow {
    fn measure(&mut self, cx: &mut Cx<'_>, avail: Size) -> Size {
        let Some(child) = cx.children().first().copied() else {
            return Size::ZERO;
        };
        let s = cx.measure(child, Size::new(avail.w.min(self.0), avail.h));
        Size::new(width_or(avail, s.w), s.h)
    }

    fn layout(&mut self, cx: &mut Cx<'_>, r: Rect) {
        if let Some(child) = cx.children().first().copied() {
            cx.place(child, Rect::new(r.x, r.y, r.w.min(self.0), r.h));
        }
    }

    fn paint(&mut self, _: &mut Painter<'_>, _: &PaintCx) {}
}

/// The steps of the installation, the present one marked.
pub struct Steps {
    pub titles: Vec<&'static str>,
    pub at: usize,
}

impl Widget for Steps {
    fn measure(&mut self, _: &mut Cx<'_>, avail: Size) -> Size {
        let h = 76.0 + self.titles.len() as f32 * 30.0;
        Size::new(
            212.0,
            if avail.h.is_finite() {
                h.min(avail.h)
            } else {
                h
            },
        )
    }

    fn paint(&mut self, p: &mut Painter<'_>, cx: &PaintCx) {
        let theme = p.theme();
        let pal = &theme.palette;
        let r = cx.rect;
        p.star(Point::new(r.x + 34.0, r.y + 34.0), 13.0, 0.0);
        let name = Rect::new(r.x + 56.0, r.y + 14.0, r.w - 60.0, 22.0);
        p.text(
            name,
            "PinkStarOS",
            theme.fonts.heading,
            pal.text,
            Align::Start,
        );
        p.text(
            name.translate(0.0, 20.0),
            "Kosmos",
            theme.fonts.small,
            pal.text_dim,
            Align::Start,
        );
        // On low screens the steps move together instead of running out.
        let step = ((r.h - 76.0) / self.titles.len().max(1) as f32).min(30.0);
        for (i, t) in self.titles.iter().enumerate() {
            let row = Rect::new(r.x + 10.0, r.y + 72.0 + i as f32 * step, r.w - 20.0, step);
            let mark = Rect::new(row.x + 16.0, row.y + (step - 12.0) / 2.0, 12.0, 12.0);
            let label = Rect::new(row.x + 42.0, row.y, row.w - 44.0, step);
            if i == self.at {
                p.round_rect(row, 4.0, Fill::Solid(pal.pink.with_alpha(38)));
                p.round_rect(
                    Rect::new(row.x, row.y + 5.0, 3.0, step - 10.0),
                    1.5,
                    Fill::Solid(pal.pink),
                );
                p.text(label, t, theme.fonts.ui_bold, pal.text, Align::Start);
                p.star(Point::new(mark.x + 6.0, mark.y + 6.0), 7.0, 0.0);
            } else if i < self.at {
                p.check_mark(mark, pal.pink);
                p.text(label, t, theme.fonts.ui, pal.text_dim, Align::Start);
            } else {
                p.text(label, t, theme.fonts.ui, pal.text_disabled, Align::Start);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Dot,
    Check,
}

/// A radio button or check box with an explanation below its title. The
/// whole area reacts. It never changes itself: the wizard decides.
pub struct Choice {
    mark: Mark,
    title: String,
    note: String,
    on: bool,
    lines: Vec<String>,
    hover: Anim,
    armed: bool,
}

const TEXT_X: f32 = 40.0;
const PAD: f32 = 8.0;

impl Choice {
    pub fn new(mark: Mark, title: &str, note: &str, on: bool) -> Self {
        Self {
            mark,
            title: title.into(),
            note: note.into(),
            on,
            lines: Vec::new(),
            hover: Anim::new(0.0),
            armed: false,
        }
    }

    fn fade(&mut self, cx: &mut Cx<'_>, to: f32) {
        let d = cx.theme().fast();
        if self.hover.set(to, cx.now(), d) {
            cx.animate();
        }
        cx.request_paint();
    }
}

impl Widget for Choice {
    fn measure(&mut self, cx: &mut Cx<'_>, avail: Size) -> Size {
        let f = cx.theme().fonts.clone();
        let w = width_or(avail, 480.0);
        self.lines = if self.note.is_empty() {
            Vec::new()
        } else {
            wrap(&mut cx.resources().text, &self.note, f.ui, w - TEXT_X - PAD)
        };
        let h = f.ui_bold.line_height() + self.lines.len() as f32 * f.ui.line_height() + 2.0 * PAD;
        Size::new(w, h.ceil())
    }

    fn paint(&mut self, p: &mut Painter<'_>, cx: &PaintCx) {
        let theme = p.theme();
        let (pal, f) = (&theme.palette, &theme.fonts);
        let r = cx.rect;
        let hover = if cx.disabled {
            0.0
        } else {
            self.hover.value(cx.now)
        };
        if self.on {
            p.round_rect(r, 5.0, Fill::Solid(pal.pink.with_alpha(26)));
            p.outline(r, 5.0, pal.pink.with_alpha(110));
        } else if hover > 0.0 {
            p.round_rect(
                r,
                5.0,
                Fill::Solid(pal.white.with_alpha((hover * 14.0) as u8)),
            );
        }
        let line = f.ui_bold.line_height();
        let b = Rect::new(
            r.x + 12.0,
            r.y + PAD + ((line - 16.0) / 2.0).round(),
            16.0,
            16.0,
        );
        let radius = if self.mark == Mark::Dot { 8.0 } else { 3.0 };
        p.sunken(b, radius, pal.field);
        if self.on {
            match self.mark {
                Mark::Dot => {
                    let dot = b.inflate(-4.0);
                    let state = VisualState {
                        disabled: cx.disabled,
                        ..VisualState::default()
                    };
                    p.plastic(dot, dot.w / 2.0, &theme.plastic(PlasticKind::Accent, state));
                }
                Mark::Check => p.check_mark(
                    b.inflate(-2.0),
                    if cx.disabled {
                        pal.text_disabled
                    } else {
                        pal.pink
                    },
                ),
            }
        }
        let (title, note) = if cx.disabled {
            (pal.text_disabled, pal.text_disabled)
        } else {
            (pal.text, pal.text_dim)
        };
        let w = r.w - TEXT_X - PAD;
        let mut y = r.y + PAD;
        p.text(
            Rect::new(r.x + TEXT_X, y, w, line),
            &self.title,
            f.ui_bold,
            title,
            Align::Start,
        );
        y += line;
        for l in &self.lines {
            p.text(
                Rect::new(r.x + TEXT_X, y, w, f.ui.line_height()),
                l,
                f.ui,
                note,
                Align::Start,
            );
            y += f.ui.line_height();
        }
        if cx.focus_visible {
            p.focus_ring(r.inflate(-3.0), 4.0);
        }
    }

    fn event(&mut self, cx: &mut Cx<'_>, event: WidgetEvent) -> Response {
        match event {
            WidgetEvent::PointerEnter => self.fade(cx, 1.0),
            WidgetEvent::PointerLeave => self.fade(cx, 0.0),
            WidgetEvent::Press {
                button: MouseButton::Left,
                ..
            } => {
                self.armed = true;
                return Response::Capture;
            }
            WidgetEvent::Release {
                button: MouseButton::Left,
                inside,
                ..
            } => {
                if std::mem::take(&mut self.armed) && inside {
                    cx.emit(ActionKind::Clicked);
                }
            }
            WidgetEvent::Activate => cx.emit(ActionKind::Clicked),
            WidgetEvent::Key(k) if k.pressed && !k.mods.ctrl && !k.mods.alt => match k.keysym {
                Keysym::SPACE => cx.emit(ActionKind::Clicked),
                s if s.is_enter() => cx.emit(ActionKind::Activated(0)),
                Keysym::UP => cx.emit(ActionKind::ValueChanged(-1.0)),
                Keysym::DOWN => cx.emit(ActionKind::ValueChanged(1.0)),
                _ => return Response::Ignored,
            },
            _ => return Response::Ignored,
        }
        Response::Handled
    }

    fn focusable(&self) -> bool {
        true
    }

    fn animate(&mut self, cx: &mut Cx<'_>, now: Instant) -> bool {
        cx.request_paint();
        self.hover.running(now)
    }

    fn speech(&self) -> Option<Speech> {
        let kind = if self.mark == Mark::Dot {
            tr("Auswahl")
        } else {
            tr("Kästchen")
        };
        Some(Speech::new(
            &format!("{}. {}", self.title, self.note),
            kind,
            on_off(self.on),
        ))
    }
}

/// A line of text in the colour of its meaning. As a notice it stands on
/// a tinted ground.
pub struct Note {
    text: String,
    tone: Tone,
    boxed: bool,
    lines: Vec<String>,
}

impl Note {
    pub fn new(tone: Tone, text: &str) -> Self {
        Self {
            text: text.into(),
            tone,
            boxed: false,
            lines: Vec::new(),
        }
    }

    pub fn boxed(mut self) -> Self {
        self.boxed = true;
        self
    }
}

impl Widget for Note {
    fn measure(&mut self, cx: &mut Cx<'_>, avail: Size) -> Size {
        let f = cx.theme().fonts.ui;
        let w = width_or(avail, 480.0);
        let (px, py) = if self.boxed { (28.0, 14.0) } else { (0.0, 0.0) };
        self.lines = wrap(&mut cx.resources().text, &self.text, f, w - px);
        Size::new(w, (self.lines.len() as f32 * f.line_height() + py).ceil())
    }

    fn paint(&mut self, p: &mut Painter<'_>, cx: &PaintCx) {
        let theme = p.theme();
        let color = tone(theme, self.tone);
        let r = cx.rect;
        let (x, mut y) = if self.boxed {
            p.round_rect(r, 4.0, Fill::Solid(color.with_alpha(30)));
            p.fill_rect(Rect::new(r.x, r.y, 3.0, r.h), color);
            (r.x + 16.0, r.y + 7.0)
        } else {
            (r.x, r.y)
        };
        let ink = if self.boxed {
            theme.palette.text
        } else {
            color
        };
        let f = theme.fonts.ui;
        for l in &self.lines {
            p.text(
                Rect::new(x, y, r.right() - x, f.line_height()),
                l,
                f,
                ink,
                Align::Start,
            );
            y += f.line_height();
        }
    }
}

/// The three logos, decoded once.
#[derive(Clone)]
pub struct Logos(Arc<[Option<Pixmap>; 3]>);

impl Logos {
    /// All surfaces of Orbit are dark, so are the grounds of the logos.
    pub fn new() -> Self {
        let load = |b| Pixmap::decode_png(art::logo(b, true)).ok();
        Self(Arc::new([
            load(Brand::PinkStarOs),
            load(Brand::MoritzLabs),
            load(Brand::MadeByMoritz),
        ]))
    }

    fn get(&self, b: Brand) -> Option<&Pixmap> {
        self.0[match b {
            Brand::PinkStarOs => 0,
            Brand::MoritzLabs => 1,
            Brand::MadeByMoritz => 2,
        }]
        .as_ref()
    }

    /// Draws it as large as `r` allows, in its middle.
    fn draw(&self, p: &mut Painter<'_>, r: Rect, b: Brand, opacity: f32) {
        let Some(pix) = self.get(b) else { return };
        let ratio = pix.height() as f32 / pix.width() as f32;
        let w = r.w.min(r.h / ratio).max(1.0);
        let h = w * ratio;
        p.image(
            Rect::new(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h),
            pix,
            opacity,
        );
    }
}

pub struct Logo(pub Logos);

impl Widget for Logo {
    fn measure(&mut self, _: &mut Cx<'_>, avail: Size) -> Size {
        let w = width_or(avail, 460.0).min(460.0);
        Size::new(w, (w * 400.0 / 1024.0).round())
    }

    fn paint(&mut self, p: &mut Painter<'_>, cx: &PaintCx) {
        let r = cx.rect;
        self.0.draw(
            p,
            Rect::new(r.x, r.y, r.w.min(460.0), r.h),
            Brand::PinkStarOs,
            1.0,
        );
    }
}

/// What there is to read while the installation runs.
pub struct Slides {
    logos: Logos,
    before: Option<Slide>,
    now: Slide,
    count: usize,
    at: usize,
    turn: Anim,
}

impl Slides {
    pub fn new(logos: Logos, first: Slide, count: usize) -> Self {
        Self {
            logos,
            before: None,
            now: first,
            count,
            at: 0,
            turn: Anim::new(1.0),
        }
    }

    pub fn show(&mut self, cx: &mut Cx<'_>, slide: Slide, at: usize) {
        self.before = Some(std::mem::replace(&mut self.now, slide));
        self.at = at;
        self.turn.jump(0.0);
        let d = if cx.theme().animation.enabled {
            Duration::from_millis(700)
        } else {
            Duration::ZERO
        };
        self.turn.set(1.0, cx.now(), d);
        cx.animate();
        cx.request_paint();
    }

    fn slide(&self, p: &mut Painter<'_>, r: Rect, s: &Slide, opacity: f32) {
        let theme = p.theme();
        let pal = &theme.palette;
        let title = FontSpec::display(26.0, true);
        let body = FontSpec::ui(16.0);
        let link = FontSpec {
            mono: true,
            ..FontSpec::ui(15.0)
        };
        let inner = Rect::new(r.x + 24.0, r.y, (r.w - 48.0).max(1.0), r.h);
        let width = inner.w.min(620.0);
        let titles = wrap(p.text_renderer(), s.title, title, inner.w);
        let lines = wrap(p.text_renderer(), s.text, body, width);
        let words = titles.len() as f32 * title.line_height()
            + lines.len() as f32 * body.line_height()
            + 62.0;
        let room = (r.h - words - 48.0).max(0.0);
        let logo = room.min(240.0);
        let mut y = r.y + ((r.h - words - logo - 24.0) / 2.0).max(8.0);
        if logo >= 40.0 {
            let w = inner.w.min(560.0);
            self.logos.draw(
                p,
                Rect::new(inner.x + (inner.w - w) / 2.0, y, w, logo),
                s.brand,
                opacity,
            );
            y += logo + 24.0;
        }
        let mut line = |p: &mut Painter<'_>, t: &str, f: FontSpec, c: Rgba| {
            p.text(
                Rect::new(inner.x, y, inner.w, f.line_height()),
                t,
                f,
                c.fade(opacity),
                Align::Center,
            );
            y += f.line_height();
        };
        for t in &titles {
            line(p, t, title, pal.text);
        }
        for l in &lines {
            line(p, l, body, pal.text_dim);
        }
        y += 14.0;
        let c = pal.pink.fade(opacity);
        p.text(
            Rect::new(inner.x, y, inner.w, link.line_height()),
            s.link,
            link,
            c,
            Align::Center,
        );
    }
}

impl Widget for Slides {
    fn measure(&mut self, _: &mut Cx<'_>, avail: Size) -> Size {
        Size::new(width_or(avail, 640.0), 260.0)
    }

    fn paint(&mut self, p: &mut Painter<'_>, cx: &PaintCx) {
        let pal = &p.theme().palette;
        let r = cx.rect;
        p.sunken(r, 6.0, pal.ink);
        let r = r.inflate(-2.0);
        p.push_clip(r);
        // Out first, then in: two logos over each other are a mess.
        let t = self.turn.value(cx.now);
        let area = Rect::new(r.x, r.y, r.w, r.h - 26.0);
        match &self.before {
            Some(old) if t < 0.5 => self.slide(p, area, old, 1.0 - 2.0 * t),
            Some(_) => self.slide(p, area, &self.now, 2.0 * t - 1.0),
            None => self.slide(p, area, &self.now, 1.0),
        }
        let left = r.x + (r.w - self.count as f32 * 16.0) / 2.0;
        for i in 0..self.count {
            let c = if i == self.at {
                pal.pink
            } else {
                pal.outline_hover
            };
            p.round_rect(
                Rect::new(left + i as f32 * 16.0 + 5.0, r.bottom() - 20.0, 6.0, 6.0),
                3.0,
                Fill::Solid(c),
            );
        }
        p.pop_clip();
    }

    fn animate(&mut self, cx: &mut Cx<'_>, now: Instant) -> bool {
        cx.request_paint();
        self.turn.running(now)
    }
}

// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Draws the pages of the wizard and turns keys into changes.

use std::collections::HashMap;
use std::time::Instant;

use kosmos_core::slides::{slides, Brand, Slide, SECONDS};
use kosmos_wizard::{art, Field, Page, PageId, Redraw, Tone, Value, Wizard};
use orbit_i18n::tr;

use crate::picture::Picture;
use crate::screen::{
    style, wrap, Rgb, Screen, Style, AMBER, DIM, GREEN, INK, LIGHT, LINE, PANEL, PINK, RED, TEXT,
    WINE,
};
use crate::term::Key;

const SIDE: usize = 24;

/// Something the keyboard can reach.
#[derive(Debug, Clone, PartialEq)]
enum Item {
    Opt {
        id: String,
        index: usize,
        enabled: bool,
    },
    Check {
        id: String,
        on: bool,
        enabled: bool,
    },
    Combo {
        id: String,
        options: Vec<String>,
        selected: usize,
    },
    Input {
        id: String,
        value: String,
    },
    Button {
        id: String,
    },
    Back,
    Next,
}

struct Popup {
    id: String,
    title: String,
    options: Vec<String>,
    /// Typed so far; narrows the list.
    filter: String,
    at: usize,
}

impl Popup {
    fn hits(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        (0..self.options.len())
            .filter(|i| self.options[*i].to_lowercase().contains(&f))
            .collect()
    }
}

#[derive(Default)]
struct Row {
    parts: Vec<(String, Style)>,
    item: Option<usize>,
    /// Column of the text cursor.
    cursor: Option<usize>,
    /// Columns of the logo that starts here.
    logo: usize,
}

/// What the main loop has to do after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Nothing,
    Quit,
}

pub struct View {
    focus: usize,
    scroll: usize,
    cursor: usize,
    popup: Option<Popup>,
    /// A question that a second press of the same key answers with yes.
    quit: bool,
    log: bool,
    page: Option<PageId>,
    logos: HashMap<&'static str, Picture>,
    started: Instant,
    pub palette: Option<&'static [Rgb; 16]>,
}

fn key_of(b: Brand) -> &'static str {
    match b {
        Brand::PinkStarOs => "pinkstaros",
        Brand::MoritzLabs => "moritzlabs",
        Brand::MadeByMoritz => "madebymoritz",
    }
}

fn tone(t: Tone) -> Style {
    let fg = match t {
        Tone::Plain => TEXT,
        Tone::Dim => DIM,
        Tone::Good => GREEN,
        Tone::Warning => AMBER,
        Tone::Danger => RED,
    };
    style(fg, INK)
}

impl View {
    pub fn new() -> Self {
        let mut logos = HashMap::new();
        for b in [Brand::PinkStarOs, Brand::MoritzLabs, Brand::MadeByMoritz] {
            if let Some(mut p) = Picture::decode(art::logo(b, true)) {
                if b == Brand::PinkStarOs {
                    p = p.with_line(320, "O P E R A T I N G   S Y S T E M");
                }
                logos.insert(key_of(b), p);
            }
        }
        Self {
            focus: 0,
            scroll: 0,
            cursor: 0,
            popup: None,
            quit: false,
            log: false,
            page: None,
            logos,
            started: Instant::now(),
            palette: None,
        }
    }

    fn items(page: &Page) -> Vec<Item> {
        let mut v = Vec::new();
        for f in &page.fields {
            match f {
                Field::Radio { id, options, .. } => {
                    v.extend(options.iter().enumerate().map(|(index, o)| Item::Opt {
                        id: id.clone(),
                        index,
                        enabled: o.enabled,
                    }))
                }
                Field::Check {
                    id, on, enabled, ..
                } => v.push(Item::Check {
                    id: id.clone(),
                    on: *on,
                    enabled: *enabled,
                }),
                Field::Combo {
                    id,
                    options,
                    selected,
                    ..
                } => v.push(Item::Combo {
                    id: id.clone(),
                    options: options.clone(),
                    selected: *selected,
                }),
                Field::Input { id, value, .. } => v.push(Item::Input {
                    id: id.clone(),
                    value: value.clone(),
                }),
                Field::Button { id, .. } => v.push(Item::Button { id: id.clone() }),
                _ => {}
            }
        }
        if page.next.is_some() {
            v.push(Item::Next);
        }
        if page.back {
            v.push(Item::Back);
        }
        v
    }

    fn reachable(i: &Item) -> bool {
        !matches!(
            i,
            Item::Opt { enabled: false, .. } | Item::Check { enabled: false, .. }
        )
    }

    /// After a change of the page: start at the top, on the chosen option
    /// where there is one.
    fn settle(&mut self, page: &Page, items: &[Item]) {
        if self.page != Some(page.id) {
            // A page still waiting for the service is empty and comes again.
            self.page = (!items.is_empty()).then_some(page.id);
            self.scroll = 0;
            self.popup = None;
            self.focus = items.iter().position(Self::reachable).unwrap_or(0);
            if let Some(Field::Radio { id, selected, .. }) = page.fields.iter().find(|f| {
                matches!(
                    f,
                    Field::Radio { .. }
                        | Field::Input { .. }
                        | Field::Check { .. }
                        | Field::Combo { .. }
                )
            }) {
                let at = items
                    .iter()
                    .position(|i| matches!(i, Item::Opt { id: o, index, enabled: true } if o == id && index == selected));
                self.focus = at.unwrap_or(self.focus);
            }
            self.at_end(items);
        }
        if self.focus >= items.len() {
            self.focus = items.len().saturating_sub(1);
            self.at_end(items);
        }
    }

    fn at_end(&mut self, items: &[Item]) {
        self.cursor = match items.get(self.focus) {
            Some(Item::Input { value, .. }) => value.chars().count(),
            _ => 0,
        };
    }

    fn step(&mut self, items: &[Item], forward: bool) {
        let n = items.len();
        if n == 0 {
            return;
        }
        let mut at = self.focus;
        for _ in 0..n {
            at = if forward {
                (at + 1) % n
            } else {
                (at + n - 1) % n
            };
            if Self::reachable(&items[at]) {
                break;
            }
        }
        self.focus = at;
        self.at_end(items);
    }

    pub fn key(&mut self, w: &mut Wizard, k: Key) -> Act {
        if k == Key::Ctrl('c') || k == Key::F(10) {
            if self.quit {
                if w.installing() {
                    w.cancel();
                    self.quit = false;
                    return Act::Nothing;
                }
                return Act::Quit;
            }
            self.quit = true;
            return Act::Nothing;
        }
        self.quit = false;
        if w.installing() {
            if matches!(k, Key::Char('l' | 'L') | Key::F(2)) {
                self.log = !self.log;
            }
            if matches!(k, Key::Char('m' | 'M')) {
                w.set_music(!w.music());
            }
            return Act::Nothing;
        }
        if self.popup.is_some() {
            self.popup_key(w, k);
            return Act::Nothing;
        }
        let page = w.page();
        let items = Self::items(&page);
        self.settle(&page, &items);
        let item = items.get(self.focus).cloned();
        if let Some(Item::Input { id, value }) = &item {
            if self.edit(w, id, value, k) {
                return Act::Nothing;
            }
        }
        match k {
            Key::Tab | Key::Down => self.step(&items, true),
            Key::BackTab | Key::Up => self.step(&items, false),
            Key::Escape => {
                w.back();
            }
            Key::Home => {
                self.focus = items.iter().position(Self::reachable).unwrap_or(0);
                self.at_end(&items);
            }
            Key::End => {
                self.focus = items
                    .iter()
                    .position(|i| *i == Item::Next)
                    .unwrap_or(self.focus);
            }
            Key::PageDown => {
                for _ in 0..6 {
                    self.step(&items, true);
                }
            }
            Key::PageUp => {
                for _ in 0..6 {
                    self.step(&items, false);
                }
            }
            Key::Enter | Key::Char(' ') => self.press(w, &page, item, &items, k == Key::Enter),
            Key::Left | Key::Right => match item {
                Some(Item::Combo {
                    id,
                    options,
                    selected,
                }) => {
                    let to = if k == Key::Right {
                        (selected + 1).min(options.len().saturating_sub(1))
                    } else {
                        selected.saturating_sub(1)
                    };
                    w.set(&id, Value::Index(to));
                }
                Some(Item::Next | Item::Back) => self.step(&items, k == Key::Left),
                _ => {}
            },
            _ => {}
        }
        Act::Nothing
    }

    fn press(
        &mut self,
        w: &mut Wizard,
        page: &Page,
        item: Option<Item>,
        items: &[Item],
        enter: bool,
    ) {
        match item {
            Some(Item::Opt { id, index, .. }) => {
                let already = page.fields.iter().any(
                    |f| matches!(f, Field::Radio { id: r, selected, .. } if *r == id && *selected == index),
                );
                if already && enter {
                    // Enter on what is chosen already moves on.
                    self.focus = items
                        .iter()
                        .position(|i| *i == Item::Next)
                        .unwrap_or(self.focus);
                } else if w.set(&id, Value::Index(index)) != Redraw::Nothing {
                    self.follow(
                        w,
                        &Item::Opt {
                            id,
                            index,
                            enabled: true,
                        },
                    );
                }
            }
            Some(Item::Check { id, on, .. }) => {
                w.set(&id, Value::On(!on));
            }
            Some(Item::Combo {
                id,
                options,
                selected,
            }) => {
                let title = page
                    .fields
                    .iter()
                    .find_map(|f| match f {
                        Field::Combo { id: c, label, .. } if *c == id => Some(label.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                self.popup = Some(Popup {
                    id,
                    title,
                    options,
                    filter: String::new(),
                    at: selected,
                });
            }
            Some(Item::Button { id }) => {
                w.press(&id);
            }
            Some(Item::Next) => {
                w.forward();
            }
            Some(Item::Back) => {
                w.back();
            }
            Some(Item::Input { .. }) | None => {}
        }
    }

    /// Keeps the focus where it was when fields come and go above it.
    fn follow(&mut self, w: &Wizard, item: &Item) {
        let page = w.page();
        let same = |i: &Item| match (i, item) {
            (
                Item::Opt {
                    id: a, index: x, ..
                },
                Item::Opt {
                    id: b, index: y, ..
                },
            ) => a == b && x == y,
            _ => i == item,
        };
        if let Some(at) = Self::items(&page).iter().position(same) {
            self.focus = at;
        }
    }

    /// `true` if the key was for the text.
    fn edit(&mut self, w: &mut Wizard, id: &str, value: &str, k: Key) -> bool {
        let mut v: Vec<char> = value.chars().collect();
        self.cursor = self.cursor.min(v.len());
        match k {
            Key::Char(c) => {
                v.insert(self.cursor, c);
                self.cursor += 1;
            }
            Key::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                v.remove(self.cursor);
            }
            Key::Delete if self.cursor < v.len() => {
                v.remove(self.cursor);
            }
            Key::Backspace | Key::Delete => return true,
            Key::Ctrl('u') => {
                v.clear();
                self.cursor = 0;
            }
            Key::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                return true;
            }
            Key::Right => {
                self.cursor = (self.cursor + 1).min(v.len());
                return true;
            }
            Key::Home | Key::Ctrl('a') => {
                self.cursor = 0;
                return true;
            }
            Key::End | Key::Ctrl('e') => {
                self.cursor = v.len();
                return true;
            }
            Key::Enter => {
                let items = Self::items(&w.page());
                self.step(&items, true);
                return true;
            }
            _ => return false,
        }
        w.set(id, Value::Text(v.into_iter().collect()));
        true
    }

    fn popup_key(&mut self, w: &mut Wizard, k: Key) {
        let Some(p) = self.popup.as_mut() else { return };
        let hits = p.hits();
        let at = hits.iter().position(|h| *h == p.at).unwrap_or(0);
        let mut go = |to: usize| {
            p.at = hits
                .get(to.min(hits.len().saturating_sub(1)))
                .copied()
                .unwrap_or(0)
        };
        match k {
            Key::Up => go(at.saturating_sub(1)),
            Key::Down => go(at + 1),
            Key::PageUp => go(at.saturating_sub(10)),
            Key::PageDown => go(at + 10),
            Key::Home => go(0),
            Key::End => go(usize::MAX),
            Key::Escape => self.popup = None,
            Key::Enter => {
                if let (Some(to), id) = (hits.get(at).copied(), p.id.clone()) {
                    self.popup = None;
                    w.set(&id, Value::Index(to));
                }
            }
            Key::Char(c) => {
                p.filter.push(c);
                p.at = p.hits().first().copied().unwrap_or(p.at);
            }
            Key::Backspace => {
                p.filter.pop();
            }
            _ => {}
        }
    }

    pub fn draw(&mut self, w: &Wizard, width: usize, height: usize) -> Screen {
        let mut s = Screen::new(width, height);
        s.palette = self.palette;
        if width < 50 || height < 15 {
            for (i, l) in wrap(
                tr("Das Terminal ist zu klein. Nötig sind 50 × 15 Zeichen."),
                width,
            )
            .iter()
            .enumerate()
            {
                s.text(0, i, width, l, style(TEXT, INK));
            }
            return s;
        }
        let page = w.page();
        let items = Self::items(&page);
        self.settle(&page, &items);
        self.bar(&mut s, &page);
        if w.installing() {
            self.installing(&mut s, w);
        } else {
            let side = if width >= 96 { SIDE } else { 0 };
            if side > 0 {
                self.steps(&mut s, &page);
            }
            self.page(&mut s, w, &page, &items, side);
        }
        self.help(&mut s, w);
        if self.popup.is_some() {
            self.list(&mut s);
        }
        s
    }

    fn bar(&self, s: &mut Screen, page: &Page) {
        let ground = style(TEXT, PANEL);
        s.fill(0, 0, s.w, 1, ground);
        let x = s.text(2, 0, 20, "PinkStarOS", style(PINK, PANEL).bold());
        s.text(x + 1, 0, 20, "Kosmos", style(DIM, PANEL));
        let title = page.id.title();
        let n = title.chars().count();
        s.text(s.w.saturating_sub(n + 2), 0, n, title, ground);
    }

    fn steps(&self, s: &mut Screen, page: &Page) {
        let at = PageId::ALL.iter().position(|p| *p == page.id).unwrap_or(0);
        for y in 1..s.h - 1 {
            s.put(SIDE, y, '│', style(LINE, INK));
        }
        for (i, p) in PageId::ALL.iter().enumerate() {
            let (mark, st) = match i.cmp(&at) {
                std::cmp::Ordering::Less => ('+', style(DIM, INK)),
                std::cmp::Ordering::Equal => ('>', style(PINK, INK).bold()),
                std::cmp::Ordering::Greater => (' ', style(LINE, INK)),
            };
            s.put(2, 3 + i, mark, st);
            s.text(4, 3 + i, SIDE - 5, p.title(), st);
        }
    }

    fn page(&mut self, s: &mut Screen, w: &Wizard, page: &Page, items: &[Item], side: usize) {
        let x = side + 3;
        let inner = (s.w - x - 3).min(88);
        let mut y = 2;
        s.text(x, y, inner, &page.title, style(TEXT, INK).bold());
        y += 1;
        for i in 0..page.title.chars().count().min(inner) {
            s.put(x + i, y, '─', style(if i < 6 { PINK } else { LINE }, INK));
        }
        y += 1;
        if !page.lead.is_empty() {
            for l in wrap(&page.lead, inner) {
                s.text(x, y, inner, &l, style(DIM, INK));
                y += 1;
            }
        }
        for (t, n) in w.notices() {
            for l in wrap(&n, inner.saturating_sub(2)) {
                s.text(x, y, 2, "! ", tone(t).bold());
                s.text(x + 2, y, inner - 2, &l, tone(t));
                y += 1;
            }
        }
        if w.busy() {
            s.text(x, y, inner, tr("Einen Moment …"), style(LIGHT, INK));
            y += 1;
        }
        y += 1;
        let space = (s.h - 3).saturating_sub(y);
        let rows = self.rows(page, items, inner, space);
        // Keep the focused rows in view, with their notes.
        let first = rows.iter().position(|r| r.item == Some(self.focus));
        let last = rows.iter().rposition(|r| r.item == Some(self.focus));
        if let (Some(a), Some(b)) = (first, last) {
            if b >= self.scroll + space {
                self.scroll = b + 1 - space;
            }
            if a < self.scroll {
                self.scroll = a;
            }
            if a < 3 {
                self.scroll = 0;
            }
        } else {
            // On the buttons: show the end.
            self.scroll = rows.len().saturating_sub(space);
        }
        self.scroll = self.scroll.min(rows.len().saturating_sub(space));
        for (i, r) in rows.iter().enumerate().skip(self.scroll).take(space) {
            let yy = y + i - self.scroll;
            if r.logo > 0 {
                if let Some(p) = self.logos.get("pinkstaros") {
                    if yy + p.rows(r.logo) <= y + space {
                        p.draw(s, x, yy, r.logo);
                    }
                }
            }
            let mut at = x;
            for (t, st) in &r.parts {
                at = s.text(at, yy, (x + inner).saturating_sub(at), t, *st);
            }
            if let (Some(c), Some(f)) = (r.cursor, r.item) {
                if f == self.focus {
                    s.cursor = Some((x + c, yy));
                }
            }
        }
        if self.scroll > 0 {
            s.put(x + inner + 1, y, '▲', style(PINK, INK));
        }
        if self.scroll + space < rows.len() {
            s.put(
                x + inner + 1,
                y + space.saturating_sub(1),
                '▼',
                style(PINK, INK),
            );
        }
        self.buttons(s, page, items, x);
    }

    fn buttons(&self, s: &mut Screen, page: &Page, items: &[Item], x: usize) {
        let y = s.h - 2;
        let on = |i: &Item| items.get(self.focus) == Some(i);
        let look = |focused: bool, danger: bool| match (focused, danger) {
            (true, true) => style(TEXT, PINK).bold(),
            (true, false) => style(INK, PINK).bold(),
            (false, _) => style(TEXT, PANEL),
        };
        let mut at = x;
        if page.back {
            at = s.text(
                at,
                y,
                40,
                &format!("  {}  ", tr("Zurück")),
                look(on(&Item::Back), false),
            );
            at += 2;
        }
        if let Some(n) = &page.next {
            s.text(
                at,
                y,
                60,
                &format!("  {n}  "),
                look(on(&Item::Next), page.danger),
            );
        }
    }

    /// The fields as lines of text.
    fn rows(&self, page: &Page, items: &[Item], width: usize, space: usize) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let plain = style(TEXT, INK);
        let dim = style(DIM, INK);
        let hot = style(INK, PINK).bold();
        let mut item = 0;
        let line = |parts: Vec<(String, Style)>, item: Option<usize>| Row {
            parts,
            item,
            ..Row::default()
        };
        for f in &page.fields {
            match f {
                Field::Logo => {
                    // Leaves room for what follows on small screens.
                    let rest = page.fields.len() + 4;
                    let rows = space.saturating_sub(rest).clamp(0, 13);
                    let Some(p) = self.logos.get("pinkstaros").filter(|_| rows >= 5) else {
                        continue;
                    };
                    let cols = p.fit(width.min(64), rows);
                    let n = p.rows(cols);
                    out.push(Row {
                        logo: cols,
                        ..Row::default()
                    });
                    out.extend((0..n).map(|_| Row::default()));
                }
                Field::Heading(t) => {
                    if !out.is_empty() {
                        out.push(Row::default());
                    }
                    out.push(line(vec![(t.clone(), style(LIGHT, INK).bold())], None));
                }
                Field::Text(t, text) => {
                    out.extend(
                        wrap(text, width)
                            .into_iter()
                            .map(|l| line(vec![(l, tone(*t))], None)),
                    );
                }
                Field::Table(rows) => {
                    let key = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0) + 2;
                    for (k, v) in rows {
                        for (i, l) in wrap(v, width.saturating_sub(key)).into_iter().enumerate() {
                            let k = if i == 0 { k.as_str() } else { "" };
                            out.push(line(vec![(format!("{k:<key$}"), dim), (l, plain)], None));
                        }
                    }
                }
                Field::Radio {
                    options, selected, ..
                } => {
                    for (i, o) in options.iter().enumerate() {
                        let here = item == self.focus;
                        let mark = if i == *selected { "(•) " } else { "( ) " };
                        let st = match (here, o.enabled) {
                            (true, _) => hot,
                            (_, true) => plain,
                            _ => style(LINE, INK),
                        };
                        let m = if i == *selected && !here {
                            style(PINK, INK)
                        } else {
                            st
                        };
                        out.push(line(
                            vec![(mark.into(), m), (format!("{} ", o.title), st)],
                            Some(item),
                        ));
                        self.note(&mut out, &o.note, width, item, o.enabled);
                        item += 1;
                    }
                }
                Field::Check {
                    label,
                    note,
                    on,
                    enabled,
                    ..
                } => {
                    let here = item == self.focus;
                    let st = match (here, enabled) {
                        (true, _) => hot,
                        (_, true) => plain,
                        _ => dim,
                    };
                    let m = if *on && !here { style(PINK, INK) } else { st };
                    let mark = if *on { "[x] " } else { "[ ] " };
                    for (i, l) in wrap(label, width.saturating_sub(5)).into_iter().enumerate() {
                        let mark = if i == 0 { mark } else { "    " };
                        out.push(line(
                            vec![(mark.into(), m), (format!("{l} "), st)],
                            Some(item),
                        ));
                    }
                    self.note(&mut out, note, width, item, true);
                    item += 1;
                }
                Field::Combo {
                    label,
                    options,
                    selected,
                    ..
                } => {
                    let here = item == self.focus;
                    out.push(line(vec![(label.clone(), dim)], Some(item)));
                    let v = options.get(*selected).map_or("", String::as_str);
                    let w = width.clamp(20, 52) - 4;
                    let v: String = v.chars().take(w).collect();
                    let st = if here { hot } else { style(TEXT, PANEL) };
                    out.push(line(vec![(format!(" {v:<w$} ▼ "), st)], Some(item)));
                    item += 1;
                }
                Field::Input {
                    label,
                    value,
                    hint,
                    secret,
                    ..
                } => {
                    let here = item == self.focus;
                    out.push(line(vec![(label.clone(), dim)], Some(item)));
                    let w = width.clamp(20, 60) - 2;
                    let n = value.chars().count();
                    let cursor = self.cursor.min(n);
                    // Long values move under the cursor.
                    let from = if here {
                        cursor.saturating_sub(w - 1)
                    } else {
                        0
                    };
                    let shown: String = if *secret {
                        std::iter::repeat_n('•', n.saturating_sub(from).min(w)).collect()
                    } else {
                        value.chars().skip(from).take(w).collect()
                    };
                    let ground = if here { WINE } else { PANEL };
                    let (t, st) = if n == 0 {
                        (hint.clone(), style(DIM, ground))
                    } else {
                        (shown, style(TEXT, ground))
                    };
                    let t: String = t.chars().take(w).collect();
                    let mut r = line(vec![(format!(" {t:<w$} "), st)], Some(item));
                    r.cursor = Some(1 + cursor - from);
                    out.push(r);
                    item += 1;
                }
                Field::Button { label, .. } => {
                    let here = item == self.focus;
                    if !out.last().is_none_or(|r| r.parts.is_empty()) {
                        out.push(Row::default());
                    }
                    out.push(line(
                        vec![(
                            format!("  {label}  "),
                            if here { hot } else { style(TEXT, PANEL) },
                        )],
                        Some(item),
                    ));
                    item += 1;
                }
            }
        }
        debug_assert!(item <= items.len());
        out
    }

    fn note(&self, out: &mut Vec<Row>, note: &str, width: usize, item: usize, enabled: bool) {
        if note.is_empty() {
            return;
        }
        for l in wrap(note, width.saturating_sub(4)) {
            out.push(Row {
                parts: vec![(
                    format!("    {l}"),
                    style(if enabled { DIM } else { LINE }, INK),
                )],
                item: Some(item),
                ..Row::default()
            });
        }
    }

    fn help(&self, s: &mut Screen, w: &Wizard) {
        let y = s.h - 1;
        let ground = style(DIM, PANEL);
        s.fill(0, y, s.w, 1, ground);
        if self.quit {
            let t = if w.installing() {
                tr("Noch einmal F10: Installation anhalten")
            } else {
                tr("Noch einmal F10: Installer beenden")
            };
            s.text(2, y, s.w - 3, t, style(AMBER, PANEL).bold());
            return;
        }
        let t = if w.installing() {
            tr("L Protokoll · M Musik · F10 Anhalten")
        } else if self.popup.is_some() {
            tr("↑ ↓ Wählen · Tippen sucht · Enter Übernehmen · Esc Zurück")
        } else {
            tr("↑ ↓ Bewegen · Enter Wählen · Esc Zurück · F10 Beenden")
        };
        s.text(2, y, s.w - 3, t, ground);
    }

    fn list(&self, s: &mut Screen) {
        let Some(p) = &self.popup else { return };
        let hits = p.hits();
        let w = (p
            .options
            .iter()
            .map(|o| o.chars().count())
            .max()
            .unwrap_or(0)
            + 4)
        .max(p.title.chars().count() + 6)
        .clamp(30, s.w - 4);
        let h = (hits.len() + 4).clamp(5, s.h - 4);
        let (x, y) = ((s.w - w) / 2, (s.h - h) / 2);
        let frame = style(PINK, PANEL);
        s.fill(x, y, w, h, style(TEXT, PANEL));
        for i in 0..w {
            s.put(x + i, y, '─', frame);
            s.put(x + i, y + h - 1, '─', frame);
        }
        for i in 0..h {
            s.put(x, y + i, '│', frame);
            s.put(x + w - 1, y + i, '│', frame);
        }
        for (cx, cy, c) in [
            (x, y, '┌'),
            (x + w - 1, y, '┐'),
            (x, y + h - 1, '└'),
            (x + w - 1, y + h - 1, '┘'),
        ] {
            s.put(cx, cy, c, frame);
        }
        s.text(x + 2, y, w - 4, &format!(" {} ", p.title), frame.bold());
        let head = if p.filter.is_empty() {
            tr("Tippen sucht").to_owned()
        } else {
            p.filter.clone()
        };
        s.text(
            x + 2,
            y + 1,
            w - 4,
            &head,
            style(if p.filter.is_empty() { DIM } else { LIGHT }, PANEL),
        );
        let rows = h - 4;
        let at = hits.iter().position(|i| *i == p.at).unwrap_or(0);
        let top = at
            .saturating_sub(rows / 2)
            .min(hits.len().saturating_sub(rows));
        for (i, n) in hits.iter().enumerate().skip(top).take(rows) {
            let st = if i == at {
                style(INK, PINK).bold()
            } else {
                style(TEXT, PANEL)
            };
            let t: String = p.options[*n].chars().take(w - 4).collect();
            s.text(
                x + 1,
                y + 2 + i - top,
                w - 2,
                &format!(" {t:<0$}", w - 3),
                st,
            );
        }
        if hits.is_empty() {
            s.text(
                x + 2,
                y + 2,
                w - 4,
                tr("Nichts gefunden"),
                style(DIM, PANEL),
            );
        }
    }

    fn slide(&self) -> Slide {
        let all = slides();
        let n = (self.started.elapsed().as_secs() / SECONDS) as usize;
        all[n % all.len()]
    }

    /// Restarts the slides, so the thanks come first.
    pub fn restart_slides(&mut self) {
        self.started = Instant::now();
    }

    fn installing(&self, s: &mut Screen, w: &Wizard) {
        let inner = (s.w - 6).min(90);
        let x = (s.w - inner) / 2;
        let foot = s.h - 6;
        if self.log {
            let rows = foot.saturating_sub(3);
            let skip = w.log.len().saturating_sub(rows);
            for (i, l) in w.log.iter().skip(skip).enumerate() {
                s.text(x, 2 + i, inner, l, style(DIM, INK));
            }
        } else {
            self.advert(s, x, inner, foot);
        }
        // Progress.
        let p = w.status.overall();
        s.text(x, foot, inner - 6, &w.progress_text(), style(TEXT, INK));
        let pct = format!("{:.0} %", p * 100.0);
        s.text(
            x + inner - pct.chars().count(),
            foot,
            6,
            &pct,
            style(LIGHT, INK).bold(),
        );
        let full = (p * inner as f64).round() as usize;
        for i in 0..inner {
            s.put(
                x + i,
                foot + 1,
                if i < full { '█' } else { '░' },
                style(if i < full { PINK } else { LINE }, INK),
            );
        }
        for (i, (t, n)) in w.notices().iter().enumerate().take(2) {
            s.text(x, foot + 2 + i, inner, n, tone(*t));
        }
    }

    fn advert(&self, s: &mut Screen, x: usize, inner: usize, foot: usize) {
        let slide = self.slide();
        let text = wrap(slide.text, inner.min(70));
        // Title, text, link and the gaps between them.
        let below = text.len() + 5;
        let room = foot.saturating_sub(3 + below);
        let mut y = 2;
        if let Some(p) = self.logos.get(key_of(slide.brand)).filter(|_| room >= 3) {
            let cols = p.fit(inner.min(72), room.min(16));
            let rows = p.rows(cols);
            y += (room - rows.min(room)) / 2;
            p.draw(s, x + (inner - cols) / 2, y, cols);
            y += rows + 1;
        }
        let mut center = |y: usize, t: &str, st: Style| {
            let n = t.chars().count().min(inner);
            s.text(x + (inner - n) / 2, y, inner, t, st);
        };
        center(y, slide.title, style(TEXT, INK).bold());
        y += 1;
        for l in &text {
            center(y, l, style(DIM, INK));
            y += 1;
        }
        center(y + 1, slide.link, style(PINK, INK).bold());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kosmos_core::client::Client;
    use orbit_i18n::Language;

    /// The language belongs to the whole process, and tests run side by side.
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LANGUAGE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn settle(w: &mut Wizard, c: &Client) {
        for _ in 0..10 {
            for t in w.tasks() {
                let o = t.run(c);
                w.done(o);
            }
        }
    }

    fn text(s: &Screen) -> String {
        (0..s.h).map(|y| s.line(y) + "\n").collect()
    }

    /// Through the whole installer with nothing but the keyboard.
    #[test]
    fn a_mirror_by_keyboard() {
        let _one = alone();
        kosmos_wizard::add_catalogs();
        orbit_i18n::add_catalog(crate::CATALOG_EN);
        let c = Client::demo();
        let mut w = Wizard::new(Language::German);
        let mut v = View::new();
        settle(&mut w, &c);
        for (cols, rows) in [(80, 24), (132, 43), (50, 15)] {
            v.draw(&w, cols, rows);
        }
        let keys = |w: &mut Wizard, v: &mut View, list: &[Key]| {
            for k in list {
                v.draw(w, 80, 24);
                assert_eq!(v.key(w, *k), Act::Nothing);
                settle(w, &c);
            }
        };
        let next = |v: &mut View, w: &Wizard| {
            v.draw(w, 80, 24);
            let items = View::items(&w.page());
            v.focus = items.iter().position(|i| *i == Item::Next).unwrap_or(0);
        };
        // Enter on the chosen language leads to the button, Enter again on.
        keys(&mut w, &mut v, &[Key::Enter, Key::Enter]);
        assert_eq!(w.current(), PageId::Keyboard);
        keys(&mut w, &mut v, &[Key::Enter]);
        assert!(text(&v.draw(&w, 80, 24)).contains("Tippen sucht"));
        for ch in "Neo 2".chars() {
            keys(&mut w, &mut v, &[Key::Char(ch)]);
        }
        keys(&mut w, &mut v, &[Key::Enter]);
        assert_eq!(w.plan.keyboard.variant, "neo");
        while w.current() != PageId::Storage {
            let before = w.current();
            next(&mut v, &w);
            keys(&mut w, &mut v, &[Key::Enter]);
            assert_ne!(before, w.current(), "{:?}", w.notices());
        }
        // Down over the kind of target to the file systems.
        keys(
            &mut w,
            &mut v,
            &[
                Key::Down,
                Key::Down,
                Key::Down,
                Key::Down,
                Key::Down,
                Key::Enter,
            ],
        );
        assert!(w.plan.is_zfs(), "{}", text(&v.draw(&w, 80, 40)));
        next(&mut v, &w);
        keys(&mut w, &mut v, &[Key::Enter]);
        keys(&mut w, &mut v, &[Key::Char(' '), Key::Down, Key::Char(' ')]);
        let t = text(&v.draw(&w, 80, 40));
        assert_eq!(t.matches("[x]").count(), 2, "{t}");
        next(&mut v, &w);
        keys(&mut w, &mut v, &[Key::Enter]);
        assert_eq!(w.current(), PageId::Account);
        for word in ["Moritz", "", "geheim123", "geheim123"] {
            for ch in word.chars() {
                keys(&mut w, &mut v, &[Key::Char(ch)]);
            }
            keys(&mut w, &mut v, &[Key::Enter]);
        }
        assert!(
            !text(&v.draw(&w, 80, 40)).contains("geheim"),
            "passwords stay hidden"
        );
        while w.current() != PageId::Summary {
            next(&mut v, &w);
            let before = w.current();
            keys(&mut w, &mut v, &[Key::Enter]);
            assert_ne!(before, w.current(), "{:?}", w.notices());
        }
        next(&mut v, &w);
        keys(&mut w, &mut v, &[Key::Enter]);
        assert_eq!(w.current(), PageId::Summary);
        v.focus = 0;
        keys(&mut w, &mut v, &[Key::Char(' ')]);
        next(&mut v, &w);
        keys(&mut w, &mut v, &[Key::Enter]);
        assert!(w.installing());
        let t = text(&v.draw(&w, 80, 24));
        assert!(t.contains("Danke fürs Installieren"), "{t}");
    }

    #[test]
    fn enter_keeps_the_language_of_the_menu() {
        let _one = alone();
        kosmos_wizard::add_catalogs();
        let mut w = Wizard::new(Language::English);
        let mut v = View::new();
        let _ = v.draw(&w, 80, 24);
        settle(&mut w, &Client::demo());
        let _ = v.draw(&w, 80, 24);
        assert_eq!(v.focus, 1);
        v.key(&mut w, Key::Enter);
        assert_eq!(w.plan.language, "en");
    }

    #[test]
    fn every_page_fits_80_by_24() {
        let _one = alone();
        kosmos_wizard::add_catalogs();
        let c = Client::demo();
        let mut w = Wizard::new(Language::German);
        let mut v = View::new();
        settle(&mut w, &c);
        let t = text(&v.draw(&w, 80, 24));
        assert!(t.contains("Weiter") || t.contains("Los geht's"), "{t}");
        assert!(t.contains('▄'), "the logo is there");
        assert!(text(&v.draw(&w, 40, 10)).contains("zu klein"));
    }
}

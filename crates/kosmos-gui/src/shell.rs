// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The window: draws the pages of the wizard and hands changes back.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use kosmos_core::client::Client;
use kosmos_core::slides::{slides, SECONDS};
use kosmos_wizard::jukebox::Jukebox;
use kosmos_wizard::{Field, Outcome, Page, PageId, Redraw, Task, Value, Wizard};
use orbit_i18n::tr;
use orbit_kit::app::Placement;
use orbit_kit::geom::{Insets, Size};
use orbit_kit::layout::{CrossAlign, Flex, Grid, Spacer, Surface};
use orbit_kit::wayland::{self, Error, Repeat, Runtime, Window, WindowDesc};
use orbit_kit::widgets::{
    Button, ButtonKind, ComboBox, Label, LabelStyle, MessageDialog, MessageKind, ProgressBar,
    ScrollArea, Separator, TextArea, TextField,
};
use orbit_kit::{Action, ActionKind, App, WidgetId};
use orbit_settings::{InputSettings, Store};

use crate::widgets::{Choice, Logo, Logos, Mark, Narrow, Note, Slides, Steps};

const POLL: Duration = Duration::from_millis(250);
/// Widest line of text and widest form.
const WIDTH: f32 = 760.0;

/// What a widget stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Option(String, usize),
    Check(String),
    Combo(String),
    Input(String),
    Button(String),
}

/// The widgets of the present page.
struct Ids {
    notices: WidgetId,
    body: WidgetId,
    back: Option<WidgetId>,
    next: Option<WidgetId>,
    quit: WidgetId,
    content: Option<WidgetId>,
    keys: Vec<(WidgetId, Key)>,
    install: Option<Install>,
}

/// What the frame around the fields says. If it changes, all is drawn anew.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    page: PageId,
    installing: bool,
    title: String,
    lead: String,
    back: bool,
    next: Option<String>,
}

impl Frame {
    fn of(w: &Wizard, page: &Page) -> Self {
        Self {
            page: page.id,
            installing: w.installing(),
            title: page.title.clone(),
            lead: page.lead.clone(),
            back: page.back,
            next: page.next.clone(),
        }
    }
}

/// The view while the installation runs.
struct Install {
    slides: WidgetId,
    log: WidgetId,
    toggle: WidgetId,
    music: WidgetId,
    text: WidgetId,
    percent: WidgetId,
    bar: WidgetId,
    /// Lines the log shows already, and whether it is in front.
    logged: usize,
    open: bool,
}

fn add_flex(app: &mut App, parent: WidgetId, w: impl orbit_kit::Widget) -> WidgetId {
    let id = app.add_child(parent, w);
    app.update_props(id, |p| p.flex = 1.0);
    id
}

fn insets(left: f32, top: f32, right: f32, bottom: f32) -> Insets {
    Insets {
        left,
        top,
        right,
        bottom,
    }
}

/// Names of devices and networks may contain `&`, which marks a mnemonic.
fn plain(text: &str) -> String {
    text.replace('&', "&&")
}

/// The frame around a page.
fn frame(app: &mut App, w: &Wizard, page: &Page, demo: bool) -> Ids {
    if let Some(old) = app.root() {
        app.remove(old);
    }
    let root = app.add(
        Flex::row()
            .cross(CrossAlign::Stretch)
            .surface(Surface::Window),
    );
    app.set_root(root);

    let side = app.add_child(
        root,
        Flex::column()
            .cross(CrossAlign::Stretch)
            .padding(insets(0.0, 0.0, 0.0, 14.0))
            .surface(Surface::Raised),
    );
    let at = PageId::ALL.iter().position(|p| *p == page.id).unwrap_or(0);
    add_flex(
        app,
        side,
        Steps {
            titles: PageId::ALL.iter().map(|p| p.title()).collect(),
            at,
        },
    );
    let foot = app.add_child(
        side,
        Flex::column()
            .padding(insets(14.0, 0.0, 14.0, 0.0))
            .spacing(8.0),
    );
    if demo {
        app.add_child(
            foot,
            Label::new(tr("Vorschau, nichts wird verändert")).style(LabelStyle::Small),
        );
    }
    let quit = app.add_child(
        foot,
        Button::new(if w.installing() {
            tr("Anhalten")
        } else {
            tr("Beenden")
        }),
    );

    let main = add_flex(
        app,
        root,
        Flex::column()
            .cross(CrossAlign::Stretch)
            .padding(insets(36.0, 26.0, 28.0, 18.0))
            .spacing(10.0),
    );
    app.add_child(
        main,
        Label::new(&plain(&page.title)).style(LabelStyle::Heading),
    );
    if !page.lead.is_empty() {
        let narrow = app.add_child(main, Narrow(WIDTH));
        app.add_child(
            narrow,
            Label::paragraph(&plain(&page.lead)).style(LabelStyle::Dim),
        );
    }
    let narrow = app.add_child(main, Narrow(WIDTH));
    let notices = app.add_child(
        narrow,
        Flex::column().cross(CrossAlign::Stretch).spacing(6.0),
    );
    let body = if w.installing() {
        add_flex(
            app,
            main,
            Flex::column().cross(CrossAlign::Stretch).spacing(10.0),
        )
    } else {
        add_flex(app, main, ScrollArea::vertical())
    };
    let (mut back, mut next) = (None, None);
    if page.back || page.next.is_some() {
        app.add_child(main, Separator::horizontal());
        let row = app.add_child(main, Flex::row().spacing(12.0).cross(CrossAlign::Center));
        add_flex(app, row, Spacer::flexible());
        if page.back {
            back = Some(app.add_child(row, Button::new(tr("Zurück"))));
        }
        if let Some(n) = &page.next {
            next = Some(app.add_child(row, Button::new(n).kind(ButtonKind::Default)));
        }
        for id in [back, next].into_iter().flatten() {
            app.update_props(id, |p| p.min = Size::new(130.0, 30.0));
        }
    }
    Ids {
        notices,
        body,
        back,
        next,
        quit,
        content: None,
        keys: Vec::new(),
        install: None,
    }
}

/// The fields of a page; returns what can be used, in order.
fn fields(
    app: &mut App,
    body: WidgetId,
    page: &Page,
    logos: &Logos,
) -> (WidgetId, Vec<(WidgetId, Key)>) {
    let content = app.add_child(body, Narrow(WIDTH));
    let col = app.add_child(
        content,
        Flex::column()
            .cross(CrossAlign::Stretch)
            .spacing(6.0)
            // Room for the focus ring at the edges.
            .padding(insets(4.0, 4.0, 12.0, 12.0)),
    );
    let mut keys = Vec::new();
    for f in &page.fields {
        match f {
            Field::Logo => {
                app.add_child(col, Logo(logos.clone()));
            }
            Field::Heading(t) => {
                app.add_child(col, Spacer::new(1.0, 6.0));
                app.add_child(col, Label::new(&plain(t)).style(LabelStyle::Bold));
            }
            Field::Text(tone, t) => {
                app.add_child(col, Note::new(*tone, t));
            }
            Field::Table(rows) => {
                let grid = app.add_child(col, Grid::new(2).spacing(28.0, 4.0).stretch(1));
                for (k, v) in rows {
                    app.add_child(grid, Label::paragraph(&plain(k)).style(LabelStyle::Dim));
                    app.add_child(grid, Label::paragraph(&plain(v)));
                }
            }
            Field::Radio {
                id,
                options,
                selected,
            } => {
                for (i, o) in options.iter().enumerate() {
                    let w = app.add_child(
                        col,
                        Choice::new(Mark::Dot, &o.title, &o.note, i == *selected),
                    );
                    app.update_props(w, |p| p.disabled = !o.enabled);
                    keys.push((w, Key::Option(id.clone(), i)));
                }
            }
            Field::Check {
                id,
                label,
                note,
                on,
                enabled,
            } => {
                let w = app.add_child(col, Choice::new(Mark::Check, label, note, *on));
                app.update_props(w, |p| p.disabled = !*enabled);
                keys.push((w, Key::Check(id.clone())));
            }
            Field::Combo {
                id,
                label,
                options,
                selected,
            } => {
                app.add_child(col, Label::new(&plain(label)).style(LabelStyle::Dim));
                let row = app.add_child(col, Flex::row());
                let w = app.add_child(row, ComboBox::new(options).selected(*selected).width(420.0));
                keys.push((w, Key::Combo(id.clone())));
            }
            Field::Input {
                id,
                label,
                value,
                hint,
                secret,
            } => {
                app.add_child(col, Label::new(&plain(label)).style(LabelStyle::Dim));
                let row = app.add_child(col, Flex::row());
                let field = TextField::new(value)
                    .placeholder(hint)
                    .password(*secret)
                    .width(420.0);
                keys.push((app.add_child(row, field), Key::Input(id.clone())));
            }
            Field::Button { id, label } => {
                app.add_child(col, Spacer::new(1.0, 4.0));
                let row = app.add_child(col, Flex::row());
                keys.push((
                    app.add_child(row, Button::new(&plain(label))),
                    Key::Button(id.clone()),
                ));
            }
        }
    }
    (content, keys)
}

/// Slides or log, with the progress below.
fn install(app: &mut App, body: WidgetId, logos: &Logos, music: bool) -> Install {
    let all = slides();
    let first = all[0];
    let slides = add_flex(app, body, Slides::new(logos.clone(), first, all.len()));
    let log = add_flex(app, body, TextArea::new("").monospace(true).read_only(true));
    app.update_props(log, |p| p.hidden = true);
    let row = app.add_child(body, Flex::row().spacing(12.0).cross(CrossAlign::Center));
    let text = add_flex(app, row, Label::new(""));
    let percent = app.add_child(row, Label::new("").style(LabelStyle::Bold));
    let music = app.add_child(
        row,
        Button::new(tr("Musik"))
            .kind(ButtonKind::Toggle)
            .checked(music),
    );
    let toggle = app.add_child(row, Button::new(tr("Protokoll")).kind(ButtonKind::Toggle));
    let bar = app.add_child(body, ProgressBar::new(Some(0.0)));
    Install {
        slides,
        log,
        toggle,
        music,
        text,
        percent,
        bar,
        logged: usize::MAX,
        open: false,
    }
}

struct Shell {
    w: Wizard,
    client: Client,
    window: Window,
    demo: bool,
    logos: Logos,
    ids: Ids,
    shown: Frame,
    question: Option<WidgetId>,
    /// A question about the state is on its way.
    asking: bool,
    /// The layout Orbit types with, layout and variant.
    layout: (String, String),
    /// Counts the installations, so that timers of an old one end.
    round: u32,
    jukebox: Jukebox,
}

type Shared = Rc<RefCell<Shell>>;

impl Shell {
    fn build(&mut self, app: &mut App) {
        let page = self.w.page();
        let same = self.shown.page == page.id;
        let kept = app.focus().and_then(|f| self.key(f)).filter(|_| same);
        self.shown = Frame::of(&self.w, &page);
        self.ids = frame(app, &self.w, &page, self.demo);
        if self.w.installing() {
            self.ids.install = Some(install(app, self.ids.body, &self.logos, self.w.music()));
            self.progress(app);
        } else {
            self.fill(app, &page);
        }
        self.notices(app);
        // Where the page starts: the chosen option or the first field.
        let chosen = page.fields.iter().find_map(|f| match f {
            Field::Radio { id, selected, .. } => Some(Some(Key::Option(id.clone(), *selected))),
            Field::Check { .. } | Field::Input { .. } | Field::Combo { .. } => Some(None),
            _ => None,
        });
        let first = match chosen {
            Some(Some(k)) => self.find(&k),
            Some(None) => self
                .ids
                .keys
                .iter()
                .map(|(id, _)| *id)
                .find(|id| app.props(*id).is_some_and(|p| !p.disabled)),
            None => None,
        };
        let first = kept.and_then(|k| self.find(&k)).or(first);
        app.set_focus(first.or(self.ids.next).or(Some(self.ids.quit)));
        self.enable(app);
    }

    fn fill(&mut self, app: &mut App, page: &Page) {
        if let Some(old) = self.ids.content.take() {
            app.remove(old);
        }
        let (content, keys) = fields(app, self.ids.body, page, &self.logos);
        self.ids.content = Some(content);
        self.ids.keys = keys;
    }

    fn find(&self, key: &Key) -> Option<WidgetId> {
        self.ids
            .keys
            .iter()
            .find(|(_, k)| k == key)
            .map(|(id, _)| *id)
    }

    fn key(&self, id: WidgetId) -> Option<Key> {
        self.ids
            .keys
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, k)| k.clone())
    }

    fn notices(&self, app: &mut App) {
        for c in app.children(self.ids.notices).to_vec() {
            app.remove(c);
        }
        for (tone, text) in self.w.notices() {
            app.add_child(self.ids.notices, Note::new(tone, &text).boxed());
        }
    }

    /// The buttons wait while the service works.
    fn enable(&self, app: &mut App) {
        let busy = self.w.busy();
        for id in [self.ids.back, self.ids.next].into_iter().flatten() {
            if app.props(id).is_some_and(|p| p.disabled != busy) {
                app.update_props(id, |p| p.disabled = busy);
            }
        }
    }

    fn progress(&mut self, app: &mut App) {
        let Some(i) = &mut self.ids.install else {
            return;
        };
        let done = self.w.status.overall();
        app.with_widget::<ProgressBar, _>(i.bar, |b, cx| b.set_value(cx, Some(done)));
        let text = plain(&self.w.progress_text());
        app.with_widget::<Label, _>(i.text, |l, cx| l.set_text(cx, &text));
        let percent = format!("{:.0} %", done * 100.0);
        app.with_widget::<Label, _>(i.percent, |l, cx| l.set_text(cx, &percent));
        if i.open && i.logged != self.w.log.len() {
            i.logged = self.w.log.len();
            let all = self.w.log.join("\n");
            app.with_widget::<TextArea, _>(i.log, |t, cx| {
                t.set_text(cx, &all);
                t.set_cursor(cx, all.len());
            });
        }
    }

    /// Brings the window in step with the wizard.
    fn refresh(&mut self, rt: &mut Runtime, me: &Shared, r: Redraw) {
        let page = self.w.page();
        let now = Frame::of(&self.w, &page);
        let started = now.installing && !self.shown.installing;
        if r == Redraw::Everything {
            rt.set_title(self.window, tr("PinkStarOS installieren"));
        }
        if let Some(app) = rt.ui(self.window) {
            if r == Redraw::Everything || now != self.shown {
                self.build(app);
            } else if self.ids.install.is_some() {
                self.progress(app);
                self.notices(app);
            } else {
                if r == Redraw::Page {
                    let focus = app.focus().and_then(|f| self.key(f));
                    let cursor = app
                        .focus()
                        .and_then(|f| app.widget::<TextField>(f))
                        .map(|t| t.buffer().cursor());
                    self.fill(app, &page);
                    if let Some(id) = focus.and_then(|k| self.find(&k)) {
                        app.set_focus(Some(id));
                        if let Some(c) = cursor {
                            app.with_widget::<TextField, _>(id, |t, cx| t.select(cx, c..c));
                        }
                    }
                }
                self.notices(app);
                self.enable(app);
            }
        }
        if started {
            self.round += 1;
            self.advertise(rt, me);
        }
        self.follow_keyboard();
        self.jukebox.follow(self.w.music_now());
        self.work(rt);
    }

    /// Orbit has its own setting for the layout and follows it at once.
    fn follow_keyboard(&mut self) {
        let k = &self.w.plan.keyboard;
        let want = (k.layout.clone(), k.variant.clone());
        if self.demo || want == self.layout {
            return;
        }
        let done = Store::from_env().update::<InputSettings>(|i| {
            i.keyboard.layouts = vec![want.0.clone()];
            i.keyboard.variants = vec![want.1.clone()];
        });
        if let Err(e) = done {
            eprintln!("kosmos-gui: {e}");
        }
        self.layout = want;
    }

    /// Requests of the wizard, each on a thread of its own.
    fn work(&mut self, rt: &mut Runtime) {
        for t in self.w.tasks() {
            self.send(rt, t, false);
        }
    }

    fn send(&mut self, rt: &mut Runtime, task: Task, poll: bool) {
        let client = self.client.clone();
        let window = self.window;
        self.asking |= poll;
        let sent = rt.spawn(
            move || task.run(&client),
            move |rt, o: Outcome| answer(rt, window, o, poll),
        );
        if sent.is_err() {
            self.asking &= !poll;
        }
    }

    /// Turns the slides while this installation runs.
    fn advertise(&mut self, rt: &mut Runtime, me: &Shared) {
        let (me, round) = (Rc::clone(me), self.round);
        let every = Duration::from_secs(SECONDS);
        let mut at = 0;
        let _ = rt.add_timer(every, move |rt| {
            let Ok(s) = me.try_borrow() else {
                return Repeat::After(POLL);
            };
            let Some(i) = s.ids.install.as_ref().filter(|_| s.round == round) else {
                return Repeat::Stop;
            };
            let all = slides();
            at = (at + 1) % all.len();
            if let Some(app) = rt.ui(s.window) {
                app.with_widget::<Slides, _>(i.slides, |w, cx| w.show(cx, all[at], at));
            }
            Repeat::After(every)
        });
    }

    fn ask_quit(&mut self, rt: &mut Runtime) {
        let running = self.w.installing();
        let (title, text, yes) = if running {
            (
                tr("Installation anhalten?"),
                tr("Das neue System ist dann unvollständig und startet nicht. Gelöschte Daten kommen nicht zurück."),
                tr("Anhalten"),
            )
        } else {
            (
                tr("Installer beenden?"),
                tr("Kosmos lässt sich danach von der Konsole neu starten."),
                tr("Beenden"),
            )
        };
        let kind = if running {
            MessageKind::Warning
        } else {
            MessageKind::Question
        };
        let dialog = MessageDialog::new(kind, title, text)
            .buttons(&[yes, tr("Weitermachen")])
            .default_button(1)
            .cancel_button(1);
        if let Some(app) = rt.ui(self.window) {
            let popup = app.open_popup(dialog, Placement::Center);
            app.set_focus(Some(popup));
            self.question = Some(popup);
        }
    }

    fn quit_answer(&mut self, rt: &mut Runtime, me: &Shared, kind: &ActionKind) {
        self.question = None;
        if *kind != ActionKind::Activated(0) {
            return;
        }
        if self.w.installing() {
            self.w.cancel();
            self.refresh(rt, me, Redraw::Nothing);
        } else {
            rt.quit();
        }
    }

    fn on_action(&mut self, rt: &mut Runtime, me: &Shared, a: Action) {
        if self.question == Some(a.source) {
            self.quit_answer(rt, me, &a.kind);
            return;
        }
        if a.source == self.ids.quit && a.kind == ActionKind::Clicked {
            self.ask_quit(rt);
            return;
        }
        if self
            .ids
            .install
            .as_ref()
            .is_some_and(|i| i.toggle == a.source)
        {
            self.toggle_log(rt);
            return;
        }
        if let Some(button) = self
            .ids
            .install
            .as_ref()
            .map(|i| i.music)
            .filter(|m| *m == a.source)
        {
            let on = !self.w.music();
            self.w.set_music(on);
            if let Some(app) = rt.ui(self.window) {
                app.with_widget::<Button, _>(button, |b, cx| b.set_checked(cx, on));
            }
            self.jukebox.follow(self.w.music_now());
            return;
        }
        if a.kind == ActionKind::Clicked {
            if Some(a.source) == self.ids.next {
                let done = self.w.current() == PageId::Done;
                let r = self.w.forward();
                // Nothing restarts in the demo.
                if self.demo && done {
                    rt.quit();
                }
                self.refresh(rt, me, r);
                return;
            }
            if Some(a.source) == self.ids.back {
                let r = self.w.back();
                self.refresh(rt, me, r);
                return;
            }
        }
        if let Some(key) = self.key(a.source) {
            self.change(rt, me, a.source, key, a.kind);
        }
    }

    fn toggle_log(&mut self, rt: &mut Runtime) {
        let window = self.window;
        let Some(i) = &mut self.ids.install else {
            return;
        };
        i.open = !i.open;
        i.logged = usize::MAX;
        let (open, slides, log, toggle) = (i.open, i.slides, i.log, i.toggle);
        if let Some(app) = rt.ui(window) {
            app.update_props(slides, |p| p.hidden = open);
            app.update_props(log, |p| p.hidden = !open);
            app.with_widget::<Button, _>(toggle, |b, cx| b.set_checked(cx, open));
            self.progress(app);
        }
    }

    fn change(
        &mut self,
        rt: &mut Runtime,
        me: &Shared,
        source: WidgetId,
        key: Key,
        kind: ActionKind,
    ) {
        let r = match (key, kind) {
            (Key::Option(id, i), ActionKind::Clicked) => self.choose(&id, i),
            (Key::Option(id, i), ActionKind::Activated(_)) => {
                // Enter on what is chosen already moves on.
                if self.chosen(&id) == Some(i) {
                    self.focus_next(rt);
                    return;
                }
                self.choose(&id, i)
            }
            (Key::Option(id, i), ActionKind::ValueChanged(by)) => {
                let Some(to) = self.neighbour(rt, &id, i, by > 0.0) else {
                    return;
                };
                let r = self.choose(&id, to);
                self.refresh(rt, me, r);
                let there = self.find(&Key::Option(id, to));
                if let Some(app) = rt.ui(self.window) {
                    app.set_focus(there);
                }
                return;
            }
            (Key::Check(id), ActionKind::Clicked) => {
                let on = self.is_on(&id);
                let r = self.w.set(&id, Value::On(!on));
                r.max_page()
            }
            (Key::Check(_), ActionKind::Activated(_)) => {
                self.focus_next(rt);
                return;
            }
            (Key::Combo(id), ActionKind::Selected(Some(i))) => self.w.set(&id, Value::Index(i)),
            (Key::Input(id), ActionKind::TextChanged(t)) => {
                let r = self.w.set(&id, Value::Text(t));
                self.follow_username(rt, &id);
                r
            }
            (Key::Input(_), ActionKind::Submitted(_)) => {
                self.focus_after(rt, source);
                return;
            }
            (Key::Button(id), ActionKind::Clicked) => self.w.press(&id),
            _ => return,
        };
        self.refresh(rt, me, r);
    }

    fn choose(&mut self, id: &str, index: usize) -> Redraw {
        self.w.set(id, Value::Index(index)).max_page()
    }

    fn chosen(&self, radio: &str) -> Option<usize> {
        self.w.page().fields.iter().find_map(|f| match f {
            Field::Radio { id, selected, .. } if id == radio => Some(*selected),
            _ => None,
        })
    }

    fn is_on(&self, check: &str) -> bool {
        self.w
            .page()
            .fields
            .iter()
            .any(|f| matches!(f, Field::Check { id, on: true, .. } if id == check))
    }

    /// The next option of the same group that can be chosen.
    fn neighbour(&self, rt: &mut Runtime, id: &str, from: usize, down: bool) -> Option<usize> {
        let app = rt.ui(self.window)?;
        let group: Vec<usize> = self
            .ids
            .keys
            .iter()
            .filter_map(|(w, k)| match k {
                Key::Option(o, i) if o == id && app.props(*w).is_some_and(|p| !p.disabled) => {
                    Some(*i)
                }
                _ => None,
            })
            .collect();
        let at = group.iter().position(|i| *i == from)?;
        let to = if down { at + 1 } else { at.checked_sub(1)? };
        group.get(to).copied()
    }

    fn focus_next(&self, rt: &mut Runtime) {
        if let (Some(app), Some(next)) = (rt.ui(self.window), self.ids.next) {
            app.set_focus(Some(next));
        }
    }

    /// Enter in a text field leads to the one below or to the button.
    fn focus_after(&self, rt: &mut Runtime, source: WidgetId) {
        let at = self.ids.keys.iter().position(|(id, _)| *id == source);
        let below = at.and_then(|i| self.ids.keys.get(i + 1)).map(|(id, _)| *id);
        if let Some(app) = rt.ui(self.window) {
            app.set_focus(below.or(self.ids.next));
        }
    }

    /// The user name follows the full name until it is typed itself.
    fn follow_username(&self, rt: &mut Runtime, changed: &str) {
        if changed != "name" {
            return;
        }
        let target = self.find(&Key::Input("username".into()));
        if let (Some(id), Some(text), Some(app)) =
            (target, self.w.text_of("username"), rt.ui(self.window))
        {
            app.with_widget::<TextField, _>(id, |t, cx| t.set_text(cx, text));
        }
    }
}

/// The options draw what the wizard says, so they always need the page.
trait MaxPage {
    fn max_page(self) -> Self;
}

impl MaxPage for Redraw {
    fn max_page(self) -> Self {
        if self == Self::Everything {
            self
        } else {
            Self::Page
        }
    }
}

thread_local! {
    /// The shell for answers that come back from threads, which cannot
    /// carry an `Rc` along.
    static SHELL: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

fn answer(rt: &mut Runtime, window: Window, o: Outcome, poll: bool) {
    let Some(me) = SHELL.with(|s| s.borrow().clone()) else {
        return;
    };
    let mut s = me.borrow_mut();
    if s.window != window {
        return;
    }
    if poll {
        s.asking = false;
    }
    let r = s.w.done(o);
    s.refresh(rt, &me, r);
}

pub fn run(client: Client, w: Wizard, demo: bool, fullscreen: bool) -> Result<(), Error> {
    wayland::run(move |rt| open(rt, client, w, demo, fullscreen))
}

fn open(
    rt: &mut Runtime,
    client: Client,
    w: Wizard,
    demo: bool,
    fullscreen: bool,
) -> Result<(), Error> {
    if let Err(e) = orbit_look::follow(rt, |t| t) {
        eprintln!("kosmos-gui: {e}");
    }
    let mut desc = WindowDesc::toplevel(
        tr("PinkStarOS installieren"),
        "de.moritzlabs.Kosmos",
        Size::new(1040.0, 720.0),
    );
    desc.min_size = Some(Size::new(720.0, 480.0));
    let logos = Logos::new();
    let page = w.page();
    let mut ids = None;
    let window = rt.open_window(desc, |app| ids = Some(frame(app, &w, &page, demo)))?;
    let Some(ids) = ids else { return Ok(()) };
    if fullscreen {
        rt.set_fullscreen(window, true);
    }
    let shell = Rc::new(RefCell::new(Shell {
        shown: Frame::of(&w, &page),
        w,
        client,
        window,
        demo,
        logos,
        ids,
        question: None,
        asking: false,
        layout: Default::default(),
        round: 0,
        jukebox: Jukebox::default(),
    }));
    SHELL.with(|s| *s.borrow_mut() = Some(Rc::clone(&shell)));
    {
        let mut s = shell.borrow_mut();
        s.refresh(rt, &shell, Redraw::Everything);
    }
    let me = Rc::clone(&shell);
    rt.on_action(window, move |rt, a| me.borrow_mut().on_action(rt, &me, a));
    let me = Rc::clone(&shell);
    rt.on_close(window, move |rt| {
        let mut s = me.borrow_mut();
        // Closing the window must not leave an installation without a view.
        if s.w.installing() {
            s.ask_quit(rt);
        } else {
            rt.quit();
        }
    });
    let me = shell;
    rt.add_timer(POLL, move |rt| {
        if let Ok(mut s) = me.try_borrow_mut() {
            if !s.asking {
                if let Some(t) = s.w.poll() {
                    s.send(rt, t, true);
                }
            }
        }
        Repeat::After(POLL)
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use orbit_i18n::Language;
    use orbit_kit::event::{Event, MouseButton};
    use orbit_kit::geom::Point;
    use orbit_kit::theme::Theme;

    use super::*;

    fn settle(w: &mut Wizard, c: &Client) {
        for _ in 0..10 {
            for t in w.tasks() {
                let o = t.run(c);
                w.done(o);
            }
        }
    }

    fn draw(w: &Wizard, size: Size) -> (App, Ids) {
        let mut app = App::new(Theme::default(), size, 1.0).unwrap_or_else(|| panic!("frame"));
        let page = w.page();
        let mut ids = frame(&mut app, w, &page, true);
        if w.installing() {
            ids.install = Some(install(&mut app, ids.body, &Logos::new(), true));
        } else {
            ids.keys = fields(&mut app, ids.body, &page, &Logos::new()).1;
        }
        app.render();
        (app, ids)
    }

    /// Every page as far as the slides, on a small and on a large screen:
    /// the buttons stay in the window and no field is wider than its page.
    #[test]
    fn pages_fit() {
        crate::catalogs();
        let c = Client::demo();
        let mut w = Wizard::new(Language::German);
        settle(&mut w, &c);
        for _ in 0..PageId::ALL.len() {
            for size in [Size::new(800.0, 600.0), Size::new(1920.0, 1080.0)] {
                let (app, ids) = draw(&w, size);
                for id in [ids.back, ids.next, Some(ids.quit)].into_iter().flatten() {
                    let r = app.rect(id).unwrap_or_else(|| panic!("no place"));
                    assert!(
                        r.right() <= size.w && r.bottom() <= size.h,
                        "{:?}",
                        w.current()
                    );
                }
                for (id, key) in &ids.keys {
                    let r = app.rect(*id).unwrap_or_else(|| panic!("no place"));
                    assert!(r.w > 0.0 && r.right() <= size.w, "{key:?}");
                }
            }
            if w.installing() {
                return;
            }
            for (id, text) in [
                ("name", "Moritz"),
                ("password", "sehr geheim"),
                ("password-again", "sehr geheim"),
            ] {
                if w.current() == PageId::Account {
                    w.set(id, Value::Text(text.into()));
                }
            }
            match w.current() {
                PageId::Disks => drop(w.set("disk", Value::Index(0))),
                PageId::Summary => drop(w.set("confirm", Value::On(true))),
                _ => {}
            }
            let before = w.current();
            for _ in 0..2 {
                if w.current() == before {
                    w.forward();
                    settle(&mut w, &c);
                }
            }
            assert_ne!(w.current(), before, "{:?}", w.notices());
        }
        panic!("never installed");
    }

    #[test]
    fn a_click_on_an_option_is_told_once() {
        crate::catalogs();
        let mut w = Wizard::new(Language::German);
        settle(&mut w, &Client::demo());
        let (mut app, ids) = draw(&w, Size::new(1000.0, 700.0));
        let english = ids
            .keys
            .iter()
            .find(|(_, k)| *k == Key::Option("language".into(), 1));
        let id = english.map(|e| e.0).unwrap_or_else(|| panic!("option"));
        let r = app.rect(id).unwrap_or_else(|| panic!("no place"));
        let pos = Point::new(r.x + 200.0, r.y + 10.0);
        let now = Instant::now();
        app.handle(Event::PointerMove(pos), now);
        for pressed in [true, false] {
            app.handle(
                Event::PointerButton {
                    pos,
                    button: MouseButton::Left,
                    pressed,
                },
                now,
            );
        }
        let told = app.take_actions();
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].source, &told[0].kind), (id, &ActionKind::Clicked));
    }
}

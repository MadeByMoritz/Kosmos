// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The pages of the installer as plain data. The graphical and the text
//! front end draw the same [`Page`] and hand changes back, so a question
//! exists once and both always ask the same.
//!
//! Requests to the service take time. The wizard never waits: it returns
//! a [`Task`], the front end runs it on a thread and gives the [`Outcome`]
//! back.

pub mod art;
mod pages;

use kosmos_core::catalog::{self, Kind, Offer};
use kosmos_core::check::{self, Problem};
use kosmos_core::client::Client;
use kosmos_core::plan::{
    Account, DiskRef, Filesystem, FixedAddress, Keyboard, Mount, MountPoint, Network, Plan,
    Profile, Raid, Secrets, Ssh, Storage, Swap, Target, PLAN_VERSION,
};
use kosmos_core::proto::{
    ErrorCode, Machine, Phase, Request, Response, Review, Status, WifiNetwork,
};
use kosmos_core::sysdata;
use orbit_i18n::{tr, Language};

pub const CATALOG_EN: &str = include_str!("../i18n/en.toml");

/// Texts of this crate and the ones below it.
pub fn add_catalogs() {
    orbit_i18n::add_catalog(kosmos_core::CATALOG_EN);
    orbit_i18n::add_catalog(CATALOG_EN);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Dim,
    Good,
    Warning,
    /// Deletes data or stands in the way.
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opt {
    pub title: String,
    pub note: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// The PinkStarOS logo with the line below the name.
    Logo,
    Heading(String),
    Text(Tone, String),
    /// Label and value, line by line.
    Table(Vec<(String, String)>),
    /// One of a few, all visible with their notes.
    Radio {
        id: String,
        options: Vec<Opt>,
        selected: usize,
    },
    /// One of many.
    Combo {
        id: String,
        label: String,
        options: Vec<String>,
        selected: usize,
    },
    Check {
        id: String,
        label: String,
        note: String,
        on: bool,
        enabled: bool,
    },
    Input {
        id: String,
        label: String,
        value: String,
        hint: String,
        secret: bool,
    },
    Button {
        id: String,
        label: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageId {
    Welcome,
    Keyboard,
    Region,
    Network,
    Profile,
    Software,
    Storage,
    Disks,
    Account,
    Access,
    Summary,
    Install,
    Done,
}

impl PageId {
    pub const ALL: [PageId; 13] = [
        Self::Welcome,
        Self::Keyboard,
        Self::Region,
        Self::Network,
        Self::Profile,
        Self::Software,
        Self::Storage,
        Self::Disks,
        Self::Account,
        Self::Access,
        Self::Summary,
        Self::Install,
        Self::Done,
    ];

    /// For the list of steps at the side.
    pub fn title(self) -> &'static str {
        match self {
            Self::Welcome => tr("Willkommen"),
            Self::Keyboard => tr("Tastatur"),
            Self::Region => tr("Region"),
            Self::Network => tr("Netzwerk"),
            Self::Profile => tr("Art des Systems"),
            Self::Software => tr("Programme"),
            Self::Storage => tr("Dateisystem"),
            Self::Disks => tr("Laufwerke"),
            Self::Account => tr("Benutzer"),
            Self::Access => tr("Dienste"),
            Self::Summary => tr("Zusammenfassung"),
            Self::Install => tr("Installation"),
            Self::Done => tr("Fertig"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub id: PageId,
    pub title: String,
    pub lead: String,
    pub fields: Vec<Field>,
    pub back: bool,
    /// Label of the button that goes on, if there is one.
    pub next: Option<String>,
    /// That button starts deleting data.
    pub danger: bool,
}

/// What a front end reports back.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Index(usize),
    On(bool),
    Text(String),
}

/// What a front end has to do after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redraw {
    Nothing,
    /// Fields appeared, vanished or changed.
    Page,
    /// The language changed.
    Everything,
}

/// A request to the service, to be run away from the user interface.
#[derive(Debug, Clone)]
pub struct Task(Request);

#[derive(Debug, Clone)]
pub struct Outcome {
    request: &'static str,
    response: Response,
}

impl Task {
    pub fn run(self, client: &Client) -> Outcome {
        let request = match &self.0 {
            Request::Machine => "machine",
            Request::Review { .. } => "review",
            Request::Install { .. } => "install",
            Request::WifiConnect { .. } => "wifi-connect",
            Request::Status { .. } => "status",
            Request::Keyboard { .. } => "keyboard",
            _ => "other",
        };
        Outcome {
            request,
            response: client.call(&self.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Whole,
    Free,
    Manual,
}

pub struct Wizard {
    pub plan: Plan,
    pub machine: Option<Machine>,
    pub status: Status,
    /// The last lines of the log.
    pub log: Vec<String>,
    page: PageId,
    /// An earlier attempt has already changed the disks.
    touched: bool,
    secrets: Secrets,
    /// Repeated passwords.
    again: Secrets,
    mode: Mode,
    whole: Vec<DiskRef>,
    free: Option<DiskRef>,
    mounts: Vec<Mount>,
    keyboards: Vec<sysdata::Layout>,
    zones: Vec<String>,
    key: String,
    dns: String,
    wifi: Vec<WifiNetwork>,
    wifi_pick: usize,
    wifi_password: String,
    username_touched: bool,
    swap_mib: String,
    review: Option<Review>,
    confirmed: bool,
    problems: Vec<Problem>,
    message: Option<(Tone, String)>,
    busy: bool,
    tasks: Vec<Task>,
}

impl Wizard {
    pub fn new(language: Language) -> Self {
        orbit_i18n::set_language(language);
        let german = language == Language::German;
        let pick = |de: &str, en: &str| if german { de } else { en }.to_owned();
        let profile = Profile::Desktop;
        let mut w = Self {
            plan: Plan {
                version: PLAN_VERSION,
                language: pick("de", "en"),
                locale: pick("de_DE.UTF-8", "en_US.UTF-8"),
                keyboard: Keyboard {
                    layout: pick("de", "us"),
                    variant: String::new(),
                },
                timezone: pick("Europe/Berlin", "Etc/UTC"),
                hostname: "pinkstar".into(),
                network: Network::default(),
                profile,
                storage: Storage {
                    target: Target::WholeDisks { disks: Vec::new() },
                    filesystem: Filesystem::Ext4,
                    raid: Raid::Single,
                    encrypt: false,
                },
                account: Account::default(),
                root_login: false,
                ssh: Ssh::default(),
                browsers: catalog::defaults(Kind::Browser, profile),
                apps: catalog::defaults(Kind::App, profile),
                components: catalog::defaults(Kind::Component, profile),
                swap: Swap::Zram,
                auto_updates: true,
            },
            machine: None,
            status: Status::default(),
            log: Vec::new(),
            page: PageId::Welcome,
            touched: false,
            secrets: Secrets::default(),
            again: Secrets::default(),
            mode: Mode::Whole,
            whole: Vec::new(),
            free: None,
            mounts: Vec::new(),
            keyboards: sysdata::keyboards(),
            zones: sysdata::timezones(),
            key: String::new(),
            dns: String::new(),
            wifi: Vec::new(),
            wifi_pick: 0,
            wifi_password: String::new(),
            username_touched: false,
            swap_mib: "4096".into(),
            review: None,
            confirmed: false,
            problems: Vec::new(),
            message: None,
            busy: false,
            tasks: vec![Task(Request::Machine)],
        };
        w.apply_keyboard();
        w
    }

    /// The medium itself types with the chosen layout.
    fn apply_keyboard(&mut self) {
        self.tasks.push(Task(Request::Keyboard {
            keyboard: self.plan.keyboard.clone(),
        }));
    }

    /// Work that came up since the last call.
    pub fn tasks(&mut self) -> Vec<Task> {
        std::mem::take(&mut self.tasks)
    }

    pub fn current(&self) -> PageId {
        self.page
    }

    /// Waiting for an answer the page depends on.
    pub fn busy(&self) -> bool {
        self.busy || self.machine.is_none()
    }

    pub fn installing(&self) -> bool {
        self.page == PageId::Install && matches!(self.status.phase, Phase::Running | Phase::Idle)
    }

    /// Problems of the page the user tried to leave, and other messages.
    pub fn notices(&self) -> Vec<(Tone, String)> {
        self.message
            .iter()
            .cloned()
            .chain(self.problems.iter().map(|p| {
                let tone = if p.is_warning() {
                    Tone::Warning
                } else {
                    Tone::Danger
                };
                (tone, p.text())
            }))
            .collect()
    }

    fn ask(&mut self, r: Request) {
        self.busy = true;
        self.tasks.push(Task(r));
    }

    /// Steps the user goes through, without the ones after the start.
    fn go(&mut self, forward: bool) {
        let all = PageId::ALL;
        let at = all.iter().position(|p| *p == self.page).unwrap_or(0);
        let to = if forward {
            (at + 1).min(all.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.page = all[to];
        self.problems.clear();
        self.message = None;
        self.confirmed = false;
        match self.page {
            PageId::Network => {
                if self.machine.as_ref().is_some_and(|m| m.wifi && !m.online)
                    && self.wifi.is_empty()
                {
                    self.ask(Request::WifiScan);
                }
            }
            // A disk may have been plugged in on the way here.
            PageId::Disks => self.ask(Request::Machine),
            PageId::Summary => {
                self.finish_plan();
                self.review = None;
                let plan = self.plan.clone();
                self.ask(Request::Review { plan });
            }
            _ => {}
        }
    }

    pub fn back(&mut self) -> Redraw {
        if self.busy() || matches!(self.page, PageId::Welcome | PageId::Install | PageId::Done) {
            return Redraw::Nothing;
        }
        self.go(false);
        Redraw::Page
    }

    pub fn forward(&mut self) -> Redraw {
        if self.busy() {
            return Redraw::Nothing;
        }
        self.message = None;
        match self.page {
            PageId::Summary => return self.start(),
            PageId::Install => {
                // After an error: back to the summary, with a fresh look.
                self.page = PageId::Access;
                self.touched |= self.status.mutated;
                self.status = Status::default();
                self.go(true);
                return Redraw::Page;
            }
            PageId::Done => {
                self.ask(Request::Reboot);
                return Redraw::Page;
            }
            _ => {}
        }
        self.finish_plan();
        self.problems = self.page_problems();
        // A warning is shown once; the second click goes on.
        let stop = check::blocks(&self.problems) || (!self.problems.is_empty() && !self.confirmed);
        if stop {
            self.confirmed = !check::blocks(&self.problems);
            return Redraw::Page;
        }
        if self.page == PageId::Keyboard {
            self.tasks.push(Task(Request::Keyboard {
                keyboard: self.plan.keyboard.clone(),
            }));
        }
        self.go(true);
        Redraw::Page
    }

    fn start(&mut self) -> Redraw {
        let Some(r) = self.review.as_ref().filter(|r| !r.nonce.is_empty()) else {
            return Redraw::Nothing;
        };
        if !self.confirmed {
            self.message = Some((
                Tone::Danger,
                tr("Bitte zuerst bestätigen, was mit den Laufwerken passiert.").into(),
            ));
            return Redraw::Page;
        }
        // The passwords went with the first start. Without them the
        // service refuses, and nothing in its words says where to go.
        let gone = self.secrets.user.is_empty()
            || (self.plan.root_login && self.secrets.root.is_empty())
            || (self.plan.storage.encrypt && self.secrets.disk.is_empty());
        if gone {
            self.message = Some((
                Tone::Danger,
                tr("Nach einem Versuch sind die Passwörter nicht mehr gespeichert. Bitte zurückgehen und sie neu eingeben.").into(),
            ));
            return Redraw::Page;
        }
        let request = Request::Install {
            plan: self.plan.clone(),
            secrets: self.secrets.clone(),
            nonce: r.nonce.clone(),
            fingerprint: r.fingerprint.clone(),
        };
        self.ask(request);
        Redraw::Page
    }

    /// Stops a running installation after the current step.
    pub fn cancel(&mut self) {
        self.tasks.push(Task(Request::Cancel));
        self.message = Some((
            Tone::Warning,
            tr("Der laufende Schritt wird noch beendet.").into(),
        ));
    }

    /// Asks for progress; called about four times a second.
    pub fn poll(&self) -> Option<Task> {
        self.installing().then_some(Task(Request::Status {
            from: self.status.next,
        }))
    }

    pub fn power_off(&mut self) {
        self.tasks.push(Task(Request::PowerOff));
    }

    /// Takes the answer to a [`Task`].
    pub fn done(&mut self, o: Outcome) -> Redraw {
        if o.request == "keyboard" {
            // A serial line has no layout to change; that hinders nobody.
            return Redraw::Nothing;
        }
        if o.request != "status" && o.request != "other" {
            self.busy = false;
        }
        match o.response {
            Response::Machine { machine } => {
                self.busy = false;
                let disks = &machine.disks;
                self.whole
                    .retain(|r| disks.iter().any(|d| d.matches(r) && d.blocked().is_none()));
                if self.whole.is_empty() && self.machine.is_none() {
                    self.preselect(&machine);
                }
                let bundled = |id: &String| machine.available(id);
                self.plan.browsers.retain(bundled);
                self.plan.apps.retain(bundled);
                self.plan.components.retain(bundled);
                self.machine = Some(*machine);
                Redraw::Page
            }
            Response::Wifi { networks } => {
                self.busy = false;
                if networks.is_empty() {
                    self.message = Some((Tone::Warning, tr("Kein WLAN gefunden.").into()));
                }
                self.wifi = networks;
                self.wifi_pick = 0;
                Redraw::Page
            }
            Response::Review(r) => {
                if self.page != PageId::Summary {
                    return Redraw::Nothing;
                }
                self.problems = r.problems.clone();
                self.review = Some(r);
                Redraw::Page
            }
            Response::Status(s) => {
                let before = (self.status.phase, self.status.step);
                self.log.extend(s.log.iter().cloned());
                let extra = self.log.len().saturating_sub(400);
                self.log.drain(..extra);
                self.status = Status {
                    log: Vec::new(),
                    ..s
                };
                if self.page == PageId::Install && self.status.phase == Phase::Done {
                    self.page = PageId::Done;
                    self.message = None;
                }
                // The hint that the step is still being finished is over
                // as soon as nothing runs any more.
                if self.page == PageId::Install
                    && matches!(self.status.phase, Phase::Cancelled | Phase::Failed)
                {
                    self.message = None;
                }
                if before == (self.status.phase, self.status.step) {
                    Redraw::Nothing
                } else {
                    Redraw::Page
                }
            }
            Response::Done if o.request == "install" => {
                self.page = PageId::Install;
                self.problems.clear();
                self.message = None;
                self.status = Status::default();
                self.log.clear();
                // Not needed again, and nobody should find them here.
                self.secrets = Secrets::default();
                self.again = Secrets::default();
                Redraw::Page
            }
            Response::Done if o.request == "wifi-connect" => {
                self.wifi_password.clear();
                self.message = Some((Tone::Good, tr("Verbunden.").into()));
                self.ask(Request::Machine);
                Redraw::Page
            }
            Response::Done | Response::Hello { .. } => Redraw::Nothing,
            Response::Error { code, detail } => {
                self.busy = false;
                if o.request == "status" {
                    return Redraw::Nothing;
                }
                let mut text = code.text().to_owned();
                if !detail.is_empty() && code == ErrorCode::Failed {
                    text = format!("{text} ({detail})");
                }
                self.message = Some((Tone::Danger, text));
                if code == ErrorCode::Stale {
                    self.review = None;
                    self.confirmed = false;
                    let plan = self.plan.clone();
                    self.ask(Request::Review { plan });
                }
                Redraw::Page
            }
        }
    }

    /// Asks again after the service did not answer.
    pub fn retry(&mut self) {
        self.message = None;
        self.ask(Request::Machine);
    }

    /// The only disk that is free is the obvious choice. With two or more
    /// the user has to say which.
    fn preselect(&mut self, m: &Machine) {
        let free: Vec<_> = m
            .disks
            .iter()
            .filter(|d| d.blocked().is_none() && !d.removable)
            .collect();
        if let [only] = free.as_slice() {
            self.whole = vec![only.reference()];
        }
    }

    fn set_profile(&mut self, p: Profile) {
        if self.plan.profile == p {
            return;
        }
        self.plan.profile = p;
        let m = self.machine.as_ref();
        let list = |kind| {
            let mut v = catalog::defaults(kind, p);
            v.retain(|id| m.is_none_or(|m| m.available(id)));
            v
        };
        self.plan.browsers = list(Kind::Browser);
        self.plan.apps = list(Kind::App);
        self.plan.components = list(Kind::Component);
        self.plan.ssh.server = p == Profile::Server;
        self.plan.ssh.passwords = p == Profile::Server;
        self.plan.hostname = if p == Profile::Server {
            "pinkstar-server"
        } else {
            "pinkstar"
        }
        .into();
    }

    /// Fields of the pages into the plan.
    fn finish_plan(&mut self) {
        self.plan.storage.target = match self.mode {
            Mode::Whole => Target::WholeDisks {
                disks: self.whole.clone(),
            },
            Mode::Free => Target::FreeSpace {
                disk: self.free.clone().unwrap_or(DiskRef {
                    path: String::new(),
                    serial: String::new(),
                    size: 0,
                }),
            },
            Mode::Manual => Target::Manual {
                mounts: self.mounts.clone(),
            },
        };
        let st = &mut self.plan.storage;
        if self.mode != Mode::Whole && st.filesystem == Filesystem::Zfs {
            st.filesystem = Filesystem::Ext4;
        }
        if st.filesystem != Filesystem::Zfs {
            st.raid = Raid::Single;
        }
        if self.mode == Mode::Manual {
            st.encrypt = false;
        }
        if let Swap::File { mib } = &mut self.plan.swap {
            if st.filesystem == Filesystem::Zfs {
                self.plan.swap = Swap::Zram;
            } else {
                *mib = self.swap_mib.trim().parse().unwrap_or(0);
            }
        }
        self.plan.ssh.keys = self
            .key
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        if let Some(a) = &mut self.plan.network.fixed {
            a.dns = self
                .dns
                .split([' ', ','])
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
        }
    }

    /// What keeps the user on the current page.
    fn page_problems(&self) -> Vec<Problem> {
        let none = Machine::default();
        let m = self.machine.as_ref().unwrap_or(&none);
        let disk_words = |p: &Problem| {
            matches!(
                p,
                Problem::DiskPassword
                    | Problem::SwapSize
                    | Problem::ZfsMissing
                    | Problem::ZfsSecureBoot
            )
        };
        match self.page {
            PageId::Keyboard | PageId::Region | PageId::Network => check::check_basics(&self.plan),
            PageId::Software => check::check_software(&self.plan, m),
            PageId::Storage => {
                let mut v = check::check_storage(&self.plan, m, Some(&self.secrets));
                v.retain(disk_words);
                if self.plan.storage.encrypt && self.secrets.disk != self.again.disk {
                    v.push(Problem::DiskPasswordRepeat);
                }
                v
            }
            PageId::Disks => check::check_storage(&self.plan, m, Some(&self.secrets)),
            PageId::Account => {
                let mut v = check::check_account(&self.plan, Some(&self.secrets));
                v.retain(|p| !matches!(p, Problem::SshKey | Problem::SshNoWayIn));
                if self.secrets.user != self.again.user {
                    v.push(Problem::PasswordRepeat);
                }
                if self.plan.root_login && self.secrets.root != self.again.root {
                    v.push(Problem::RootPasswordRepeat);
                }
                v
            }
            PageId::Access => {
                let mut v = check::check_account(&self.plan, None);
                v.retain(|p| matches!(p, Problem::SshKey | Problem::SshNoWayIn));
                v
            }
            _ => Vec::new(),
        }
    }

    /// Sorted by the most used: Etc last.
    fn areas(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for z in &self.zones {
            let a = z.split('/').next().unwrap_or("");
            if !v.iter().any(|x| x == a) {
                v.push(a.to_owned());
            }
        }
        v.sort_by_key(|a| (a != "Europe", a == "Etc", a.clone()));
        v
    }

    fn cities(&self, area: &str) -> Vec<String> {
        self.zones
            .iter()
            .filter(|z| z.strip_prefix(area).is_some_and(|r| r.starts_with('/')))
            .cloned()
            .collect()
    }

    /// The first wired interface is the likely one for a fixed address.
    fn interface_names(&self) -> Vec<String> {
        let mut v: Vec<_> = self
            .machine
            .iter()
            .flat_map(|m| &m.interfaces)
            .filter(|i| !i.wireless)
            .map(|i| i.name.clone())
            .collect();
        v.dedup();
        v
    }

    /// A change in the field `id`.
    pub fn set(&mut self, id: &str, value: Value) -> Redraw {
        // Whatever was wrong may be right now.
        let had = !self.problems.is_empty();
        self.problems.clear();
        if self.page != PageId::Summary {
            self.confirmed = false;
        }
        let r = self.apply(id, value);
        if had && r == Redraw::Nothing {
            // The page stays, only the notices go.
            return Redraw::Nothing;
        }
        r
    }

    fn apply(&mut self, id: &str, value: Value) -> Redraw {
        let (index, on, text) = match value {
            Value::Index(i) => (i, false, String::new()),
            Value::On(b) => (0, b, String::new()),
            Value::Text(t) => (0, false, t),
        };
        if let Some(path) = id.strip_prefix("disk:") {
            return self.toggle_disk(path, on);
        }
        if let Some(path) = id.strip_prefix("mount:") {
            return self.assign(path, index);
        }
        if let Some(path) = id.strip_prefix("format:") {
            if let Some(m) = self.mounts.iter_mut().find(|m| m.partition == path) {
                m.format = on;
            }
            return Redraw::Page;
        }
        for (prefix, list) in [
            ("browser:", &mut self.plan.browsers),
            ("app:", &mut self.plan.apps),
            ("part:", &mut self.plan.components),
        ] {
            if let Some(entry) = id.strip_prefix(prefix) {
                list.retain(|i| i != entry);
                if on {
                    list.push(entry.to_owned());
                }
                return Redraw::Nothing;
            }
        }
        match id {
            "language" => {
                let l = if index == 0 {
                    Language::German
                } else {
                    Language::English
                };
                let old = self.plan.language.clone();
                orbit_i18n::set_language(l);
                self.plan.language = l.code().into();
                if old != self.plan.language {
                    // The usual companions of the language, until chosen.
                    let (locale, layout, zone) = match l {
                        Language::German => ("de_DE.UTF-8", "de", "Europe/Berlin"),
                        Language::English => ("en_US.UTF-8", "us", "Etc/UTC"),
                    };
                    self.plan.locale = locale.into();
                    self.plan.keyboard = Keyboard {
                        layout: layout.into(),
                        variant: String::new(),
                    };
                    self.plan.timezone = zone.into();
                    self.apply_keyboard();
                }
                return Redraw::Everything;
            }
            "keyboard" => {
                if let Some(k) = self.keyboards.get(index) {
                    self.plan.keyboard = Keyboard {
                        layout: k.layout.clone(),
                        variant: k.variant.clone(),
                    };
                    self.apply_keyboard();
                }
                return Redraw::Nothing;
            }
            "keyboard-test" => return Redraw::Nothing,
            "locale" => {
                if let Some((code, _)) = sysdata::locales().get(index) {
                    self.plan.locale = (*code).into();
                }
                return Redraw::Nothing;
            }
            "area" => {
                if let Some(a) = self.areas().get(index) {
                    if let Some(z) = self.cities(a).first() {
                        self.plan.timezone = z.clone();
                    }
                }
            }
            "city" => {
                let area = self
                    .plan
                    .timezone
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .to_owned();
                if let Some(z) = self.cities(&area).get(index) {
                    self.plan.timezone = z.clone();
                }
                return Redraw::Nothing;
            }
            "wifi" => {
                self.wifi_pick = index;
                self.wifi_password.clear();
            }
            "wifi-password" => {
                self.wifi_password = text;
                return Redraw::Nothing;
            }
            "address" => {
                self.plan.network.fixed = (index == 1).then(|| {
                    let i = self
                        .machine
                        .as_ref()
                        .and_then(|m| m.interfaces.iter().find(|i| !i.wireless).cloned());
                    FixedAddress {
                        interface: i.as_ref().map(|i| i.name.clone()).unwrap_or_default(),
                        address: i.map(|i| i.address).unwrap_or_default(),
                        gateway: String::new(),
                        dns: Vec::new(),
                    }
                });
            }
            "interface" | "ip" | "gateway" => {
                let names = self.interface_names();
                if let Some(a) = &mut self.plan.network.fixed {
                    match id {
                        "interface" => a.interface = names.get(index).cloned().unwrap_or_default(),
                        "ip" => a.address = text.trim().to_owned(),
                        _ => a.gateway = text.trim().to_owned(),
                    }
                }
                return Redraw::Nothing;
            }
            "dns" => {
                self.dns = text;
                return Redraw::Nothing;
            }
            "profile" => self.set_profile(if index == 1 {
                Profile::Server
            } else {
                Profile::Desktop
            }),
            "mode" => {
                self.mode = [Mode::Whole, Mode::Free, Mode::Manual]
                    .get(index)
                    .copied()
                    .unwrap_or(Mode::Whole);
                if self.mode != Mode::Whole && self.plan.is_zfs() {
                    self.plan.storage.filesystem = Filesystem::Ext4;
                }
            }
            "filesystem" => {
                let fs = [Filesystem::Ext4, Filesystem::Btrfs, Filesystem::Zfs]
                    .get(index)
                    .copied();
                self.plan.storage.filesystem = fs.unwrap_or(Filesystem::Ext4);
                if self.plan.is_zfs() {
                    // Two free disks: the mirror is what ZFS is taken for.
                    let free = self.usable_disks();
                    if free >= 2 && self.plan.storage.raid == Raid::Single {
                        self.plan.storage.raid = Raid::Mirror;
                    }
                } else {
                    self.plan.storage.raid = Raid::Single;
                    self.whole.truncate(1);
                }
            }
            "raid" => {
                self.plan.storage.raid = Raid::ALL.get(index).copied().unwrap_or_default();
                if self.plan.storage.raid == Raid::Single {
                    self.whole.truncate(1);
                }
            }
            "encrypt" => self.plan.storage.encrypt = on,
            "swap" => {
                self.plan.swap = match index {
                    1 if !self.plan.is_zfs() => Swap::File { mib: 4096 },
                    0 => Swap::Zram,
                    _ => Swap::None,
                }
            }
            "swap-size" => {
                self.swap_mib = text;
                return Redraw::Nothing;
            }
            "disk" => {
                let list: Vec<DiskRef> = self
                    .machine
                    .iter()
                    .flat_map(|m| &m.disks)
                    .map(|d| d.reference())
                    .collect();
                let Some(d) = list.get(index).cloned() else {
                    return Redraw::Nothing;
                };
                if self.mode == Mode::Free {
                    self.free = Some(d);
                } else {
                    self.whole = vec![d];
                }
            }
            "root" => self.plan.root_login = on,
            "ssh" => {
                self.plan.ssh.server = on;
                self.plan.ssh.passwords = on;
            }
            "ssh-passwords" => {
                self.plan.ssh.passwords = on;
                return Redraw::Nothing;
            }
            "updates" => {
                self.plan.auto_updates = on;
                return Redraw::Nothing;
            }
            "confirm" => {
                self.confirmed = on;
                self.message = None;
            }
            _ => {
                self.set_text(id, text);
                return Redraw::Nothing;
            }
        }
        Redraw::Page
    }

    fn set_text(&mut self, id: &str, text: String) {
        let slot = match id {
            "name" => {
                if !self.username_touched {
                    self.plan.account.username = check::suggest_username(&text);
                }
                &mut self.plan.account.full_name
            }
            "username" => {
                self.username_touched = !text.is_empty();
                &mut self.plan.account.username
            }
            "hostname" => &mut self.plan.hostname,
            "password" => &mut self.secrets.user,
            "password-again" => &mut self.again.user,
            "root-password" => &mut self.secrets.root,
            "root-password-again" => &mut self.again.root,
            "passphrase" => &mut self.secrets.disk,
            "passphrase-again" => &mut self.again.disk,
            "ssh-key" => &mut self.key,
            _ => return,
        };
        *slot = text;
    }

    /// The value behind an input, for a front end whose other fields
    /// follow along, like the user name after the full name.
    pub fn text_of(&self, id: &str) -> Option<&str> {
        match id {
            "username" => Some(&self.plan.account.username),
            _ => None,
        }
    }

    fn usable_disks(&self) -> usize {
        self.machine
            .iter()
            .flat_map(|m| &m.disks)
            .filter(|d| d.blocked().is_none() && !d.removable)
            .count()
    }

    fn toggle_disk(&mut self, path: &str, on: bool) -> Redraw {
        let found = self
            .machine
            .iter()
            .flat_map(|m| &m.disks)
            .find(|d| d.path == path);
        let Some(d) = found.map(|d| d.reference()) else {
            return Redraw::Nothing;
        };
        self.whole.retain(|w| w.path != path);
        if on {
            self.whole.push(d);
        }
        Redraw::Page
    }

    fn assign(&mut self, path: &str, index: usize) -> Redraw {
        let part = self
            .machine
            .iter()
            .flat_map(|m| &m.disks)
            .flat_map(|d| &d.partitions)
            .find(|p| p.path == path)
            .cloned();
        self.mounts.retain(|m| m.partition != path);
        let Some(p) = part else { return Redraw::Page };
        if let Some(point) = index.checked_sub(1).and_then(|i| MountPoint::ALL.get(i)) {
            // One partition per place: the newer choice wins.
            self.mounts.retain(|m| m.point != *point);
            self.mounts.push(Mount {
                partition: p.path.clone(),
                partuuid: p.partuuid.clone(),
                point: *point,
                // Files of the user and the loaders of others stay.
                format: match point {
                    MountPoint::Root | MountPoint::Boot => true,
                    MountPoint::Efi => p.fstype != "vfat",
                    MountPoint::Home => p.fstype.is_empty(),
                },
            });
        }
        Redraw::Page
    }

    /// A press on a [`Field::Button`].
    pub fn press(&mut self, id: &str) -> Redraw {
        if self.busy {
            return Redraw::Nothing;
        }
        match id {
            "wifi-scan" => self.ask(Request::WifiScan),
            "wifi-connect" => {
                let Some(n) = self.wifi.get(self.wifi_pick).cloned() else {
                    return Redraw::Nothing;
                };
                let password = self.wifi_password.clone();
                self.message = Some((Tone::Dim, tr!("Verbinde mit {name} …", name = n.ssid)));
                self.ask(Request::WifiConnect {
                    ssid: n.ssid,
                    password,
                });
            }
            "disks-reload" => self.ask(Request::Machine),
            "retry" => self.retry(),
            "power-off" => self.power_off(),
            _ => return Redraw::Nothing,
        }
        Redraw::Page
    }

    fn offered(&self, kind: Kind) -> Vec<(&'static catalog::Entry, Offer)> {
        catalog::offered(kind, self.plan.profile)
            .map(|e| (e, e.offer(self.plan.profile)))
            .collect()
    }
}

#[cfg(test)]
mod tests;

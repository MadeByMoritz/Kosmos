// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What each page shows for the current state of the wizard.

use kosmos_core::catalog::{Kind, Offer};
use kosmos_core::disks::Disk;
use kosmos_core::layout::{compute, filesystem_note, min_root};
use kosmos_core::plan::{Filesystem, MountPoint, Profile, Raid, Swap};
use kosmos_core::proto::{Machine, Phase};
use kosmos_core::{size_text, summary, sysdata};
use orbit_i18n::{tr, tr_text};

use crate::{Field, Mode, Opt, Page, PageId, Tone, Wizard};

fn opt(title: impl Into<String>, note: impl Into<String>, enabled: bool) -> Opt {
    Opt {
        title: title.into(),
        note: note.into(),
        enabled,
    }
}

fn check(id: impl Into<String>, label: &str, note: impl Into<String>, on: bool) -> Field {
    Field::Check {
        id: id.into(),
        label: label.into(),
        note: note.into(),
        on,
        enabled: true,
    }
}

fn input(id: &str, label: &str, value: &str, hint: &str) -> Field {
    Field::Input {
        id: id.into(),
        label: label.into(),
        value: value.into(),
        hint: hint.into(),
        secret: false,
    }
}

fn secret(id: &str, label: &str, value: &str) -> Field {
    Field::Input {
        id: id.into(),
        label: label.into(),
        value: value.into(),
        hint: String::new(),
        secret: true,
    }
}

fn text(t: impl Into<String>) -> Field {
    Field::Text(Tone::Plain, t.into())
}

fn dim(t: impl Into<String>) -> Field {
    Field::Text(Tone::Dim, t.into())
}

/// `Samsung SSD 990 PRO · 1 TB · NVMe-SSD`
fn disk_title(d: &Disk) -> String {
    let name = d.name();
    let kind = d.kind();
    if name == kind {
        format!("{name} · {}", size_text(d.size))
    } else {
        format!("{name} · {} · {kind}", size_text(d.size))
    }
}

/// Path, serial number and what is on it now.
fn disk_note(d: &Disk) -> String {
    let mut parts = vec![d.path.clone()];
    if !d.serial.is_empty() {
        parts.push(tr!("Nr. {serial}", serial = d.serial));
    }
    if let Some(why) = d.blocked() {
        parts.push(why.to_owned());
    } else if d.partitions.is_empty() {
        parts.push(tr("leer").to_owned());
    } else {
        let names: Vec<String> = d
            .partitions
            .iter()
            .filter(|p| !p.fstype.is_empty())
            .map(|p| p.content())
            .collect();
        parts.push(if names.is_empty() {
            orbit_i18n::trn!(
                "{n} Partition",
                "{n} Partitionen",
                d.partitions.len() as u64
            )
        } else {
            names.join(", ")
        });
    }
    parts.join(" · ")
}

impl Wizard {
    pub fn page(&self) -> Page {
        let id = self.page;
        let Some(m) = &self.machine else {
            return self.waiting();
        };
        let (title, lead, fields) = match id {
            PageId::Welcome => self.welcome(),
            PageId::Keyboard => self.keyboard(),
            PageId::Region => self.region(),
            PageId::Network => self.network(m),
            PageId::Profile => self.profile(),
            PageId::Software => self.software(m),
            PageId::Storage => self.storage(m),
            PageId::Disks => self.disks(m),
            PageId::Account => self.account(),
            PageId::Access => self.access(),
            PageId::Summary => self.summary(m),
            PageId::Install => self.install(),
            PageId::Done => self.finished(),
        };
        let next = match id {
            PageId::Welcome => Some(tr("Los geht's").to_owned()),
            PageId::Summary => Some(tr("Jetzt installieren").to_owned()),
            PageId::Install if self.installing() => None,
            PageId::Install => Some(tr("Zurück zur Zusammenfassung").to_owned()),
            PageId::Done => Some(tr("Neu starten").to_owned()),
            _ => Some(tr("Weiter").to_owned()),
        };
        Page {
            id,
            title: title.into(),
            lead: lead.into(),
            fields,
            back: !matches!(id, PageId::Welcome | PageId::Install | PageId::Done),
            next,
            danger: id == PageId::Summary,
        }
    }

    fn waiting(&self) -> Page {
        let failed = !self.busy && self.message.is_some();
        Page {
            id: PageId::Welcome,
            title: tr("Willkommen bei PinkStarOS").into(),
            lead: if failed {
                String::new()
            } else {
                tr("Laufwerke und Netzwerk werden gesucht …").into()
            },
            fields: if failed {
                vec![
                    Field::Logo,
                    Field::Button {
                        id: "retry".into(),
                        label: tr("Noch einmal versuchen").into(),
                    },
                ]
            } else {
                vec![Field::Logo]
            },
            back: false,
            next: None,
            danger: false,
        }
    }

    fn welcome(&self) -> (&'static str, &'static str, Vec<Field>) {
        (
            tr("Willkommen bei PinkStarOS"),
            tr("Danke fürs Herunterladen! Kosmos richtet PinkStarOS in wenigen Schritten auf diesem Rechner ein. Bis zur Zusammenfassung wird nichts verändert."),
            vec![
                Field::Logo,
                Field::Heading("Sprache · Language".into()),
                Field::Radio {
                    id: "language".into(),
                    options: vec![opt("Deutsch", "", true), opt("English", "", true)],
                    selected: usize::from(self.plan.language != "de"),
                },
                check(
                    "music",
                    tr("Musik während der Installation"),
                    tr("Ein leiser Chiptune, während PinkStarOS eingerichtet wird. Lässt sich dabei jederzeit abschalten."),
                    self.music,
                ),
            ],
        )
    }

    fn keyboard(&self) -> (&'static str, &'static str, Vec<Field>) {
        let k = &self.plan.keyboard;
        let selected = self
            .keyboards
            .iter()
            .position(|l| l.layout == k.layout && l.variant == k.variant)
            .unwrap_or(0);
        (
            tr("Welche Tastatur ist angeschlossen?"),
            tr("Die Belegung gilt sofort und später auch bei der Anmeldung."),
            vec![
                Field::Combo {
                    id: "keyboard".into(),
                    label: tr("Belegung").into(),
                    options: self
                        .keyboards
                        .iter()
                        .map(|l| tr_text(&l.name).to_owned())
                        .collect(),
                    selected,
                },
                input(
                    "keyboard-test",
                    tr("Zum Ausprobieren"),
                    "",
                    tr("z. B. y, z, ß, @ und |"),
                ),
            ],
        )
    }

    fn region(&self) -> (&'static str, &'static str, Vec<Field>) {
        let zone = &self.plan.timezone;
        let area = zone.split('/').next().unwrap_or("");
        let areas = self.areas();
        let cities = self.cities(area);
        (
            tr("Wo steht der Rechner?"),
            tr("Danach richten sich Uhrzeit, Zahlen und die Sprache der Programme."),
            vec![
                Field::Combo {
                    id: "locale".into(),
                    label: tr("Sprache und Format").into(),
                    options: sysdata::locales().iter().map(|l| l.1.to_owned()).collect(),
                    selected: sysdata::locales()
                        .iter()
                        .position(|l| l.0 == self.plan.locale)
                        .unwrap_or(0),
                },
                Field::Combo {
                    id: "area".into(),
                    label: tr("Erdteil").into(),
                    selected: areas.iter().position(|a| a == area).unwrap_or(0),
                    options: areas
                        .iter()
                        .map(|a| sysdata::area_title(a).to_owned())
                        .collect(),
                },
                Field::Combo {
                    id: "city".into(),
                    label: tr("Stadt in der Zeitzone").into(),
                    selected: cities.iter().position(|c| c == zone).unwrap_or(0),
                    options: cities
                        .iter()
                        .map(|c| {
                            c.split_once('/')
                                .map_or(c.as_str(), |c| c.1)
                                .replace('_', " ")
                        })
                        .collect(),
                },
            ],
        )
    }

    fn network(&self, m: &Machine) -> (&'static str, &'static str, Vec<Field>) {
        let mut f = Vec::new();
        for i in &m.interfaces {
            let kind = if i.wireless { tr("WLAN") } else { tr("Kabel") };
            let state = if i.connected {
                i.address.clone()
            } else {
                tr("nicht verbunden").to_owned()
            };
            f.push(Field::Text(
                if i.connected { Tone::Good } else { Tone::Dim },
                format!("{kind} {} · {state}", i.name),
            ));
        }
        if m.interfaces.is_empty() {
            f.push(Field::Text(
                Tone::Warning,
                tr("Es wurde kein Netzwerkgerät gefunden.").into(),
            ));
        }
        if m.wifi {
            f.push(Field::Heading(tr("WLAN").into()));
            if !self.wifi.is_empty() {
                f.push(Field::Combo {
                    id: "wifi".into(),
                    label: tr("Netz").into(),
                    options: self
                        .wifi
                        .iter()
                        .map(|n| {
                            let lock = if n.secured { "" } else { tr(", offen") };
                            format!("{} ({} %{lock})", n.ssid, n.signal)
                        })
                        .collect(),
                    selected: self.wifi_pick,
                });
                if self.wifi.get(self.wifi_pick).is_some_and(|n| n.secured) {
                    f.push(secret(
                        "wifi-password",
                        tr("WLAN-Passwort"),
                        &self.wifi_password,
                    ));
                }
                f.push(Field::Button {
                    id: "wifi-connect".into(),
                    label: tr("Verbinden").into(),
                });
            }
            f.push(Field::Button {
                id: "wifi-scan".into(),
                label: tr("WLANs suchen").into(),
            });
        }
        if !self.interface_names().is_empty() {
            f.push(Field::Heading(tr("Adresse des neuen Systems").into()));
            let fixed = self.plan.network.fixed.as_ref();
            f.push(Field::Radio {
                id: "address".into(),
                options: vec![
                    opt(
                        tr("Automatisch"),
                        tr("Der Router vergibt die Adresse (DHCP). Das passt fast immer."),
                        true,
                    ),
                    opt(tr("Feste Adresse"), tr("Für Server im eigenen Netz."), true),
                ],
                selected: usize::from(fixed.is_some()),
            });
            if let Some(a) = fixed {
                let names = self.interface_names();
                if names.len() > 1 {
                    f.push(Field::Combo {
                        id: "interface".into(),
                        label: tr("Anschluss").into(),
                        selected: names.iter().position(|n| *n == a.interface).unwrap_or(0),
                        options: names,
                    });
                }
                f.push(input(
                    "ip",
                    tr("Adresse mit Netz"),
                    &a.address,
                    "192.168.1.10/24",
                ));
                f.push(input("gateway", tr("Gateway"), &a.gateway, "192.168.1.1"));
                f.push(input("dns", tr("DNS-Server"), &self.dns, "192.168.1.1"));
            }
        }
        (
            tr("Netzwerk"),
            if m.online {
                tr("Der Rechner ist online. Für die Installation ist das nicht nötig, alles Wichtige liegt auf dem Medium.")
            } else {
                tr("Ohne Internet geht es auch: Alles Wichtige liegt auf dem Medium.")
            },
            f,
        )
    }

    fn profile(&self) -> (&'static str, &'static str, Vec<Field>) {
        (
            tr("Was soll der Rechner werden?"),
            "",
            vec![Field::Radio {
                id: "profile".into(),
                options: vec![
                    opt(
                        summary::profile_title(Profile::Desktop),
                        tr("PinkStarOS mit grafischer Oberfläche, Browser und Programmen."),
                        true,
                    ),
                    opt(
                        summary::profile_title(Profile::Server),
                        tr("PinkStarOS so klein wie ein minimales Debian: nur Konsole, mit SSH, ohne Orbit."),
                        true,
                    ),
                ],
                selected: usize::from(self.plan.profile == Profile::Server),
            }],
        )
    }

    fn software(&self, m: &Machine) -> (&'static str, &'static str, Vec<Field>) {
        let mut f = Vec::new();
        for (kind, prefix, heading, list) in [
            (
                Kind::Browser,
                "browser:",
                tr("Browser"),
                &self.plan.browsers,
            ),
            (Kind::App, "app:", tr("Programme"), &self.plan.apps),
            (
                Kind::Component,
                "part:",
                tr("Teile von PinkStarOS"),
                &self.plan.components,
            ),
        ] {
            let offered = self.offered(kind);
            if offered.is_empty() {
                continue;
            }
            f.push(Field::Heading(heading.into()));
            for (e, offer) in offered {
                let there = m.available(e.id);
                let mut note = tr_text(e.about).to_owned();
                if let Some(size) = m.size_of(e.id).filter(|s| *s > 0) {
                    note = format!("{note} · {}", size_text(size));
                }
                if !there {
                    note = tr("Nicht auf diesem Medium, dafür braucht es Internet").into();
                } else if !m.bundled.iter().any(|b| b == e.id) {
                    note = format!("{note} · {}", tr("wird heruntergeladen"));
                }
                let always = offer == Offer::Always;
                f.push(Field::Check {
                    id: format!("{prefix}{}", e.id),
                    label: tr_text(e.title).to_owned(),
                    note,
                    on: there && (always || list.iter().any(|i| i == e.id)),
                    enabled: there && !always,
                });
            }
        }
        (
            tr("Was soll gleich dabei sein?"),
            tr("Alles lässt sich später mit PinkPkg nachholen oder entfernen."),
            f,
        )
    }

    fn storage(&self, m: &Machine) -> (&'static str, &'static str, Vec<Field>) {
        let st = &self.plan.storage;
        let whole = self.mode == Mode::Whole;
        let mut f = vec![Field::Radio {
            id: "mode".into(),
            options: vec![
                opt(tr("Ganzes Laufwerk"), tr("Alles auf dem gewählten Laufwerk wird gelöscht. Auch für den ZFS-Spiegel aus zwei Platten."), true),
                opt(tr("Neben ein anderes System"), tr("Nimmt den unpartitionierten Platz, zum Beispiel neben Windows. Vorhandenes bleibt."), true),
                opt(tr("Partitionen selbst zuordnen"), tr("Für vorhandene Partitionen, etwa mit einem eigenen /home."), true),
            ],
            selected: self.mode as usize,
        }];
        f.push(Field::Heading(tr("Dateisystem").into()));
        let zfs_note = if !m.zfs {
            tr("Auf diesem Medium fehlt ZFS für den laufenden Kernel.")
        } else if m.secure_boot {
            tr("ZFS startet nicht mit Secure Boot. Bitte Secure Boot im BIOS-Setup ausschalten oder ein anderes Dateisystem wählen.")
        } else if !whole {
            tr("ZFS belegt immer ganze Laufwerke.")
        } else {
            filesystem_note(Filesystem::Zfs)
        };
        let filesystems = [Filesystem::Ext4, Filesystem::Btrfs, Filesystem::Zfs];
        f.push(Field::Radio {
            id: "filesystem".into(),
            options: filesystems
                .iter()
                .map(|fs| match fs {
                    Filesystem::Zfs => opt("ZFS", zfs_note, m.zfs && !m.secure_boot && whole),
                    _ => opt(fs.name(), filesystem_note(*fs), true),
                })
                .collect(),
            selected: filesystems
                .iter()
                .position(|fs| *fs == st.filesystem)
                .unwrap_or(0),
        });
        if st.filesystem == Filesystem::Zfs {
            let usable = self.usable_disks();
            f.push(Field::Heading(tr("Verbund").into()));
            f.push(Field::Radio {
                id: "raid".into(),
                options: Raid::ALL
                    .iter()
                    .map(|r| {
                        opt(
                            summary::raid_title(*r),
                            summary::raid_note(*r),
                            usable >= r.min_disks() || *r == st.raid,
                        )
                    })
                    .collect(),
                selected: Raid::ALL.iter().position(|r| *r == st.raid).unwrap_or(0),
            });
        }
        if self.mode != Mode::Manual {
            f.push(Field::Heading(tr("Verschlüsselung").into()));
            f.push(check(
                "encrypt",
                tr("Laufwerk verschlüsseln"),
                tr("Bei jedem Start wird nach der Passphrase gefragt. Ohne sie sind die Daten verloren."),
                st.encrypt,
            ));
            if st.encrypt {
                f.push(secret("passphrase", tr("Passphrase"), &self.secrets.disk));
                f.push(secret(
                    "passphrase-again",
                    tr("Noch einmal"),
                    &self.again.disk,
                ));
            }
        }
        f.push(Field::Heading(tr("Auslagerung").into()));
        f.push(Field::Radio {
            id: "swap".into(),
            options: vec![
                opt(
                    "zram",
                    tr("Komprimiert im Arbeitsspeicher, schont die SSD."),
                    true,
                ),
                opt(
                    tr("Datei"),
                    tr("Fester Platz auf dem Laufwerk, nicht mit ZFS."),
                    st.filesystem != Filesystem::Zfs,
                ),
                opt(tr("Keine"), "", true),
            ],
            selected: match self.plan.swap {
                Swap::Zram => 0,
                Swap::File { .. } => 1,
                Swap::None => 2,
            },
        });
        if matches!(self.plan.swap, Swap::File { .. }) {
            f.push(input(
                "swap-size",
                tr("Größe in MB"),
                &self.swap_mib,
                "4096",
            ));
        }
        (tr("Wohin und womit?"), "", f)
    }

    fn disks(&self, m: &Machine) -> (&'static str, &'static str, Vec<Field>) {
        let mut f = Vec::new();
        let raid = self.plan.storage.raid;
        let (title, lead) = match self.mode {
            Mode::Whole if raid == Raid::Single => (
                tr("Welches Laufwerk?"),
                tr("Alles auf diesem Laufwerk wird gelöscht, aber erst nach der Bestätigung in der Zusammenfassung."),
            ),
            Mode::Whole => (
                tr("Welche Laufwerke?"),
                tr("Alles auf diesen Laufwerken wird gelöscht, aber erst nach der Bestätigung in der Zusammenfassung."),
            ),
            Mode::Free => (tr("Neben welches System?"), tr("Vorhandene Partitionen bleiben, wie sie sind.")),
            Mode::Manual => (
                tr("Welche Partition wofür?"),
                tr("Nötig ist / für das System. Alles andere darf leer bleiben."),
            ),
        };
        if m.disks.is_empty() {
            f.push(Field::Text(
                Tone::Danger,
                tr("Es wurde kein Laufwerk gefunden.").into(),
            ));
        }
        match self.mode {
            Mode::Whole if raid != Raid::Single => {
                f.push(text(format!(
                    "{}: {}",
                    summary::raid_title(raid),
                    summary::raid_note(raid)
                )));
                for d in &m.disks {
                    f.push(Field::Check {
                        id: format!("disk:{}", d.path),
                        label: disk_title(d),
                        note: disk_note(d),
                        on: self.whole.iter().any(|w| d.matches(w)),
                        enabled: d.blocked().is_none(),
                    });
                }
                if raid.accepts(self.whole.len()) {
                    let mut plan = self.plan.clone();
                    plan.storage.target = kosmos_core::plan::Target::WholeDisks {
                        disks: self.whole.clone(),
                    };
                    let size = compute(&plan, &m.disks, m.uefi)
                        .ok()
                        .and_then(|l| {
                            Some((
                                l.len(),
                                l.first()?.find(kosmos_core::layout::Role::RootPool)?.size,
                            ))
                        })
                        .map(|(n, s)| raid.usable(n, s));
                    if let Some(size) = size {
                        f.push(Field::Text(
                            Tone::Good,
                            tr!("Nutzbar im Pool: {size}", size = size_text(size)),
                        ));
                    }
                }
            }
            Mode::Whole | Mode::Free => {
                let picked = if self.mode == Mode::Free {
                    self.free.as_ref()
                } else {
                    self.whole.first()
                };
                let need = min_root(&self.plan);
                f.push(Field::Radio {
                    id: "disk".into(),
                    options: m
                        .disks
                        .iter()
                        .map(|d| {
                            let gap = d.largest_gap().map_or(0, |g| g.1);
                            let mut note = disk_note(d);
                            let mut enabled = d.blocked().is_none();
                            if self.mode == Mode::Free && enabled {
                                note = format!(
                                    "{note} · {}",
                                    tr!("frei: {size}", size = size_text(gap))
                                );
                                enabled = gap >= need;
                            }
                            opt(disk_title(d), note, enabled)
                        })
                        .collect(),
                    selected: picked
                        .and_then(|p| m.disks.iter().position(|d| d.matches(p)))
                        .unwrap_or(usize::MAX),
                });
                if self.mode == Mode::Free {
                    f.push(dim(tr!(
                        "Gebraucht werden mindestens {size} am Stück. Unter Windows lässt sich Platz in der Datenträgerverwaltung mit „Volume verkleinern“ freimachen.",
                        size = size_text(need)
                    )));
                }
            }
            Mode::Manual => self.manual(m, &mut f),
        }
        f.push(Field::Button {
            id: "disks-reload".into(),
            label: tr("Laufwerke neu suchen").into(),
        });
        (title, lead, f)
    }

    fn manual(&self, m: &Machine, f: &mut Vec<Field>) {
        let mut points = vec![tr("nicht benutzen").to_owned()];
        points.extend(MountPoint::ALL.iter().map(|p| p.path().to_owned()));
        let mut any = false;
        for d in m.disks.iter().filter(|d| !d.medium && !d.read_only) {
            let parts: Vec<_> = d
                .partitions
                .iter()
                .filter(|p| !p.mounted && p.size > 8 << 20)
                .collect();
            if parts.is_empty() {
                continue;
            }
            any = true;
            f.push(Field::Heading(disk_title(d)));
            for p in parts {
                let mount = self.mounts.iter().find(|x| x.partition == p.path);
                f.push(Field::Combo {
                    id: format!("mount:{}", p.path),
                    label: format!("{} · {} · {}", p.path, size_text(p.size), p.content()),
                    options: points.clone(),
                    selected: mount
                        .and_then(|x| MountPoint::ALL.iter().position(|q| *q == x.point))
                        .map_or(0, |i| i + 1),
                });
                if let Some(x) = mount {
                    // `/` always starts empty.
                    f.push(Field::Check {
                        id: format!("format:{}", p.path),
                        label: tr("Formatieren, löscht den Inhalt").into(),
                        note: String::new(),
                        on: x.format,
                        enabled: x.point != MountPoint::Root,
                    });
                }
            }
        }
        if !any {
            f.push(Field::Text(
                Tone::Warning,
                tr("Es gibt keine Partitionen zum Zuordnen. Bitte zurückgehen und das ganze Laufwerk nehmen.").into(),
            ));
        }
    }

    fn account(&self) -> (&'static str, &'static str, Vec<Field>) {
        let p = &self.plan;
        let mut f = vec![
            input(
                "name",
                tr("Name"),
                &p.account.full_name,
                tr("darf leer bleiben"),
            ),
            input(
                "username",
                tr("Benutzername"),
                &p.account.username,
                "moritz",
            ),
            secret("password", tr("Passwort"), &self.secrets.user),
            secret("password-again", tr("Noch einmal"), &self.again.user),
            input("hostname", tr("Rechnername"), &p.hostname, "pinkstar"),
            check(
                "root",
                tr("Anmeldung als root erlauben"),
                tr("Meist unnötig: Verwaltet wird mit sudo und dem eigenen Passwort."),
                p.root_login,
            ),
        ];
        if p.root_login {
            f.push(secret(
                "root-password",
                tr("Passwort für root"),
                &self.secrets.root,
            ));
            f.push(secret(
                "root-password-again",
                tr("Noch einmal"),
                &self.again.root,
            ));
        }
        (
            tr("Wer benutzt den Rechner?"),
            tr("Weitere Benutzer lassen sich später anlegen."),
            f,
        )
    }

    fn access(&self) -> (&'static str, &'static str, Vec<Field>) {
        let s = &self.plan.ssh;
        let mut f = vec![check(
            "ssh",
            tr("SSH-Server installieren"),
            tr("Fernzugriff auf die Konsole über das Netzwerk."),
            s.server,
        )];
        if s.server {
            f.push(check(
                "ssh-passwords",
                tr("Anmeldung mit Passwort erlauben"),
                tr("Ohne Haken kommt nur ein SSH-Schlüssel hinein."),
                s.passwords,
            ));
            f.push(input(
                "ssh-key",
                tr("Öffentlicher SSH-Schlüssel"),
                &self.key,
                "ssh-ed25519 AAAA…",
            ));
        }
        f.push(Field::Heading(tr("Updates").into()));
        f.push(check(
            "updates",
            tr("Sicherheitsupdates automatisch installieren"),
            tr("Nur die Sicherheitsupdates von Debian, im Hintergrund."),
            self.plan.auto_updates,
        ));
        (tr("Dienste und Updates"), "", f)
    }

    fn summary(&self, m: &Machine) -> (&'static str, &'static str, Vec<Field>) {
        let mut f = vec![Field::Heading(tr("Das passiert mit den Laufwerken").into())];
        let actions = summary::disk_actions(&self.plan, m);
        let deletes = actions.iter().any(|(d, _)| *d);
        for (d, line) in actions {
            f.push(Field::Text(
                if d { Tone::Danger } else { Tone::Plain },
                line,
            ));
        }
        if self.review.as_ref().is_some_and(|r| !r.nonce.is_empty()) {
            f.push(check(
                "confirm",
                if deletes {
                    tr("Ja, diese Daten löschen und PinkStarOS installieren")
                } else {
                    tr("Ja, PinkStarOS so installieren")
                },
                if deletes {
                    tr("Das lässt sich nicht rückgängig machen.")
                } else {
                    ""
                },
                self.confirmed,
            ));
        }
        f.push(Field::Heading(tr("Das wird installiert").into()));
        f.push(Field::Table(
            summary::lines(&self.plan)
                .into_iter()
                .map(|(a, b)| (a.to_owned(), b))
                .collect(),
        ));
        (
            tr("Passt alles?"),
            tr("Bis hierher wurde nichts verändert."),
            f,
        )
    }

    fn install(&self) -> (&'static str, &'static str, Vec<Field>) {
        let s = &self.status;
        match s.phase {
            Phase::Failed => {
                let mut f = Vec::new();
                if let Some(e) = &s.error {
                    f.push(Field::Table(vec![
                        (tr("Schritt").into(), e.step.title().into()),
                        (tr("Kennung").into(), e.code.clone()),
                    ]));
                    // The raw list of files says little to someone who
                    // just wrote a stick; say what it means first.
                    if e.code == "preflight.medium" {
                        f.push(text(tr(
                            "Das Installationsmedium ist beschädigt: Dateien darauf stimmen nicht mit ihren Prüfsummen überein. Meist wurde der Stick nicht vollständig beschrieben oder die ISO unvollständig geladen. Abhilfe: die Prüfsumme der ISO vergleichen, den Stick neu als Abbild schreiben oder einen anderen Stick nehmen.",
                        )));
                    }
                    f.push(text(e.detail.clone()));
                }
                f.push(dim(tr(
                    "Das ganze Protokoll liegt in /run/kosmos/install.log.",
                )));
                (
                    tr("Die Installation ist abgebrochen"),
                    if s.mutated {
                        tr("Die Laufwerke sind nicht vollständig eingerichtet. Ein neuer Versuch fängt wieder von vorne an.")
                    } else {
                        tr("An den Laufwerken wurde nichts verändert.")
                    },
                    f,
                )
            }
            Phase::Cancelled => (
                tr("Die Installation wurde angehalten"),
                if s.mutated {
                    tr("Die Laufwerke sind nicht vollständig eingerichtet. Ein neuer Versuch fängt wieder von vorne an.")
                } else {
                    tr("An den Laufwerken wurde nichts verändert.")
                },
                Vec::new(),
            ),
            _ => (tr("PinkStarOS wird installiert"), "", Vec::new()),
        }
    }

    fn finished(&self) -> (&'static str, &'static str, Vec<Field>) {
        let mut f = vec![Field::Logo];
        for n in &self.status.notes {
            f.push(Field::Text(Tone::Warning, tr_text(n).to_owned()));
        }
        f.push(text(tr(
            "Bitte beim Neustart den USB-Stick oder die DVD herausnehmen.",
        )));
        if self.plan.profile == Profile::Server && self.plan.ssh.server {
            f.push(text(tr!(
                "Danach geht die Anmeldung mit: ssh {user}@{host}",
                user = self.plan.account.username,
                host = self.plan.hostname
            )));
        }
        f.push(Field::Button {
            id: "power-off".into(),
            label: tr("Ausschalten").into(),
        });
        (
            tr("PinkStarOS ist installiert"),
            tr("Danke fürs Ausprobieren und viel Spaß damit!"),
            f,
        )
    }

    /// `Programme installieren · orbit-shell`
    pub fn progress_text(&self) -> String {
        let step = self.status.step.map_or(tr("Vorbereitung"), |s| s.title());
        if self.status.detail.is_empty() {
            step.to_owned()
        } else {
            format!("{step} · {}", self.status.detail)
        }
    }
}

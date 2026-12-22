// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The plan in words, the same for every front end.

use orbit_i18n::tr;

use crate::catalog::{self, Kind, Offer};
use crate::layout;
use crate::plan::{Filesystem, Plan, Profile, Raid, Swap, Target};
use crate::proto::Machine;
use crate::size_text;

pub fn raid_title(r: Raid) -> &'static str {
    match r {
        Raid::Single => tr("Ein Laufwerk"),
        Raid::Mirror => tr("Spiegel (RAID 1)"),
        Raid::Raid10 => "RAID 10",
        Raid::Raidz1 => "RAIDZ1",
        Raid::Raidz2 => "RAIDZ2",
    }
}

pub fn raid_note(r: Raid) -> &'static str {
    match r {
        Raid::Single => tr("Ohne Ausfallschutz."),
        Raid::Mirror => {
            tr("Ab 2 Laufwerken. Alles liegt auf jedem Laufwerk, eines darf ausfallen.")
        }
        Raid::Raid10 => {
            tr("Ab 4 Laufwerken, gerade Zahl. Schnell, aus jedem Paar darf eines ausfallen.")
        }
        Raid::Raidz1 => tr("Ab 3 Laufwerken. Eines darf ausfallen."),
        Raid::Raidz2 => tr("Ab 4 Laufwerken. Zwei dürfen ausfallen."),
    }
}

pub fn profile_title(p: Profile) -> &'static str {
    match p {
        Profile::Desktop => tr("Desktop mit Orbit"),
        Profile::Server => tr("Server ohne Desktop"),
    }
}

fn names(kind: Kind, ids: &[String], profile: Profile) -> String {
    let list: Vec<&str> = catalog::offered(kind, profile)
        .filter(|e| e.offer(profile) == Offer::Always || ids.iter().any(|i| i == e.id))
        .map(|e| orbit_i18n::tr_text(e.title))
        .collect();
    if list.is_empty() {
        tr("keine").to_owned()
    } else {
        list.join(", ")
    }
}

/// Label and value, line by line.
pub fn lines(plan: &Plan) -> Vec<(&'static str, String)> {
    let mut out = vec![
        (tr("System"), profile_title(plan.profile).to_owned()),
        (tr("Sprache"), plan.locale.clone()),
        (
            tr("Tastatur"),
            if plan.keyboard.variant.is_empty() {
                plan.keyboard.layout.clone()
            } else {
                format!("{} ({})", plan.keyboard.layout, plan.keyboard.variant)
            },
        ),
        (tr("Zeitzone"), plan.timezone.clone()),
        (
            tr("Netzwerk"),
            match &plan.network.fixed {
                None => tr("automatisch (DHCP)").to_owned(),
                Some(a) => format!("{} · {}", a.interface, a.address),
            },
        ),
        (tr("Rechnername"), plan.hostname.clone()),
        (tr("Benutzer"), plan.account.username.clone()),
        (
            tr("Anmeldung als root"),
            if plan.root_login {
                tr("ja")
            } else {
                tr("nein, Verwaltung mit sudo")
            }
            .to_owned(),
        ),
        (
            tr("SSH-Server"),
            match (plan.ssh.server, plan.ssh.passwords) {
                (false, _) => tr("nein").to_owned(),
                (true, true) => tr("ja, mit Passwort oder Schlüssel").to_owned(),
                (true, false) => tr("ja, nur mit Schlüssel").to_owned(),
            },
        ),
    ];
    if plan.profile == Profile::Desktop {
        out.push((
            tr("Browser"),
            names(Kind::Browser, &plan.browsers, plan.profile),
        ));
    }
    out.push((tr("Programme"), names(Kind::App, &plan.apps, plan.profile)));
    out.push((
        "PinkStarOS",
        names(Kind::Component, &plan.components, plan.profile),
    ));
    let st = &plan.storage;
    let mut fs = st.filesystem.name().to_owned();
    if st.filesystem == Filesystem::Zfs {
        fs = format!("{fs}, {}", raid_title(st.raid));
    }
    if st.encrypt {
        fs = format!("{fs}, {}", tr("verschlüsselt"));
    }
    out.push((tr("Dateisystem"), fs));
    out.push((
        tr("Auslagerung"),
        match plan.swap {
            Swap::Zram => tr("zram, im Arbeitsspeicher").to_owned(),
            Swap::File { mib } => tr!("Datei mit {size}", size = size_text(u64::from(mib) << 20)),
            Swap::None => tr("keine").to_owned(),
        },
    ));
    out.push((
        tr("Sicherheitsupdates"),
        if plan.auto_updates {
            tr("automatisch")
        } else {
            tr("von Hand")
        }
        .to_owned(),
    ));
    out
}

/// What happens to the disks. `true` marks what deletes data.
pub fn disk_actions(plan: &Plan, m: &Machine) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let named = |path: &str| {
        m.disks.iter().find(|d| d.path == path).map_or_else(
            || path.to_owned(),
            |d| format!("{} ({path}, {})", d.name(), size_text(d.size)),
        )
    };
    if let Target::Manual { mounts } = &plan.storage.target {
        for mo in mounts {
            let what = m
                .disks
                .iter()
                .flat_map(|d| &d.partitions)
                .find(|p| p.path == mo.partition)
                .map(|p| format!("{}, {}", size_text(p.size), p.content()))
                .unwrap_or_default();
            out.push(if mo.format {
                (
                    true,
                    tr!(
                        "{part} ({what}) wird gelöscht und zu {point}",
                        part = mo.partition,
                        what = what,
                        point = mo.point.path()
                    ),
                )
            } else {
                (
                    false,
                    tr!(
                        "{part} ({what}) bleibt erhalten und wird zu {point}",
                        part = mo.partition,
                        what = what,
                        point = mo.point.path()
                    ),
                )
            });
        }
        return out;
    }
    let Ok(layouts) = layout::compute(plan, &m.disks, m.uefi) else {
        return out;
    };
    for l in &layouts {
        if l.wipe {
            out.push((
                true,
                tr!("Alles auf {disk} wird gelöscht", disk = named(&l.disk)),
            ));
        } else {
            out.push((
                false,
                tr!(
                    "{disk} behält alles, neu kommt in den freien Platz:",
                    disk = named(&l.disk)
                ),
            ));
        }
        if let Some(esp) = &l.reuse_esp {
            out.push((
                false,
                tr!("{part} wird als EFI-Systempartition mitbenutzt", part = esp),
            ));
        }
    }
    if let Some(first) = layouts.first() {
        for p in &first.partitions {
            if p.size > 8 << 20 {
                let mut line = format!("+ {} · {}", p.role.title(), size_text(p.size));
                if layouts.len() > 1 {
                    line = format!("{line} · {}", tr("auf jedem Laufwerk"));
                }
                out.push((false, line));
            }
        }
        if let (Filesystem::Zfs, Some(p)) =
            (plan.storage.filesystem, first.find(layout::Role::RootPool))
        {
            out.push((
                false,
                tr!(
                    "Nutzbar im Pool: {size}",
                    size = size_text(plan.storage.raid.usable(layouts.len(), p.size))
                ),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::machine;
    use crate::plan::sample;

    #[test]
    fn every_wiped_disk_is_named() {
        let m = machine();
        let mut p = sample();
        p.storage.filesystem = Filesystem::Zfs;
        p.storage.raid = Raid::Mirror;
        p.storage.target = Target::WholeDisks {
            disks: vec![m.disks[0].reference(), m.disks[1].reference()],
        };
        let a = disk_actions(&p, &m);
        let wiped: Vec<_> = a.iter().filter(|(d, _)| *d).collect();
        assert_eq!(wiped.len(), 2);
        assert!(wiped[0].1.contains("/dev/nvme0n1") && wiped[1].1.contains("/dev/nvme1n1"));
        assert!(!a.iter().any(|(_, t)| t.contains("/dev/sda")));
    }

    #[test]
    fn free_space_deletes_nothing() {
        let m = machine();
        let mut p = sample();
        p.storage.target = Target::FreeSpace {
            disk: m.disks[2].reference(),
        };
        let a = disk_actions(&p, &m);
        assert!(!a.is_empty() && a.iter().all(|(d, _)| !d));
    }
}

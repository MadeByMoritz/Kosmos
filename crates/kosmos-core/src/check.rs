// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Is the plan complete, and can this machine carry it out? The front end
//! asks while the user types, the service asks again before it starts.

use orbit_i18n::tr;
use serde::{Deserialize, Serialize};

use crate::catalog;
use crate::disks::{GIB, TYPE_BIOS};
use crate::layout::{self, LayoutError};
use crate::plan::{
    Filesystem, MountPoint, Plan, Profile, Raid, Secrets, Swap, Target, PLAN_VERSION,
};
use crate::proto::Machine;
use crate::size_text;

/// Something the user has to fix or know. Codes are stable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "code")]
pub enum Problem {
    Version,
    Locale,
    Keyboard,
    Timezone,
    Hostname,
    FullName,
    Username,
    UsernameReserved,
    UserPassword,
    RootPassword,
    DiskPassword,
    PasswordRepeat,
    RootPasswordRepeat,
    DiskPasswordRepeat,
    FixedAddress,
    SshKey,
    SshNoWayIn,
    NoDisk,
    DiskMissing { path: String },
    DiskBlocked { path: String, reason: String },
    DiskTwice,
    RaidDisks { need: u64 },
    RaidNeedsZfs,
    ZfsNeedsWholeDisks,
    ZfsMissing,
    ZfsSecureBoot,
    TooSmall { need: u64, have: u64 },
    NoGap,
    TableFull,
    Unsupported,
    NoRoot,
    MountTwice { point: String },
    PartitionMissing { path: String },
    NoEsp,
    NoBiosPartition,
    RootNotFormatted,
    ManualEncryption,
    SwapFileZfs,
    SwapSize,
    Unavailable { id: String },
    LowMemory { have: u64 },
    // Only worth knowing:
    ShortPassword,
    MirrorSizes,
    NoBrowser,
}

impl Problem {
    /// Whether the installation can go ahead anyway.
    pub fn is_warning(&self) -> bool {
        matches!(
            self,
            Self::ShortPassword | Self::MirrorSizes | Self::NoBrowser | Self::LowMemory { .. }
        )
    }

    pub fn text(&self) -> String {
        match self {
            Self::Version => tr("Der Plan stammt von einer anderen Version von Kosmos.").into(),
            Self::Locale => tr("Bitte eine Sprache für das System wählen.").into(),
            Self::Keyboard => tr("Bitte eine Tastaturbelegung wählen.").into(),
            Self::Timezone => tr("Bitte eine Zeitzone wählen.").into(),
            Self::Hostname => tr("Der Rechnername darf nur a–z, 0–9 und Bindestriche enthalten, höchstens 63 Zeichen.").into(),
            Self::FullName => tr("Der Name darf keinen Doppelpunkt, kein Komma und keinen Zeilenumbruch enthalten.").into(),
            Self::Username => tr("Der Benutzername beginnt mit einem Kleinbuchstaben und enthält nur a–z, 0–9, _ und -.").into(),
            Self::UsernameReserved => tr("Diesen Benutzernamen braucht das System selbst.").into(),
            Self::UserPassword => tr("Bitte ein Passwort für das Benutzerkonto festlegen.").into(),
            Self::RootPassword => tr("Bitte ein Passwort für root festlegen.").into(),
            Self::DiskPassword => tr("Die Passphrase für die Verschlüsselung braucht mindestens 8 Zeichen.").into(),
            Self::PasswordRepeat => tr("Die beiden Passwörter sind verschieden.").into(),
            Self::RootPasswordRepeat => tr("Die beiden Passwörter für root sind verschieden.").into(),
            Self::DiskPasswordRepeat => tr("Die beiden Passphrasen sind verschieden.").into(),
            Self::FixedAddress => tr("Die feste IP-Adresse ist nicht gültig. Beispiel: 192.168.1.10/24, Gateway 192.168.1.1.").into(),
            Self::SshKey => tr("Das ist kein öffentlicher SSH-Schlüssel. Er beginnt zum Beispiel mit ssh-ed25519.").into(),
            Self::SshNoWayIn => tr("Ohne Passwort-Anmeldung braucht der SSH-Server mindestens einen Schlüssel.").into(),
            Self::NoDisk => tr("Bitte ein Laufwerk wählen.").into(),
            Self::DiskMissing { path } => tr!("{path} ist nicht mehr da oder wurde ausgetauscht.", path = path),
            Self::DiskBlocked { path, reason } => format!("{path}: {}", orbit_i18n::tr_text(reason)),
            Self::DiskTwice => tr("Ein Laufwerk ist doppelt ausgewählt.").into(),
            Self::RaidDisks { need: 4 } => tr("Dafür braucht es mindestens 4 Laufwerke, bei RAID 10 eine gerade Zahl.").into(),
            Self::RaidDisks { need: 1 } => tr("Ohne Verbund bitte genau ein Laufwerk wählen.").into(),
            Self::RaidDisks { need } => tr!("Dafür braucht es mindestens {need} Laufwerke.", need = need),
            Self::RaidNeedsZfs => tr("Mehrere Laufwerke im Verbund gibt es nur mit ZFS.").into(),
            Self::ZfsNeedsWholeDisks => tr("ZFS belegt immer ganze Laufwerke.").into(),
            Self::ZfsMissing => tr("Auf diesem Medium fehlt ZFS für den laufenden Kernel.").into(),
            Self::ZfsSecureBoot => tr("ZFS startet nicht mit Secure Boot. Bitte Secure Boot im BIOS-Setup ausschalten oder ein anderes Dateisystem wählen.").into(),
            Self::TooSmall { need, have } => tr!(
                "Zu wenig Platz: Gebraucht werden {need}, frei sind {have}.",
                need = size_text(*need),
                have = size_text(*have)
            ),
            Self::NoGap => tr("Auf diesem Laufwerk ist kein unpartitionierter Platz.").into(),
            Self::TableFull => tr("Diese MBR-Partitionstabelle hat keinen freien Platz mehr für primäre Partitionen.").into(),
            Self::Unsupported => tr("UEFI-Start neben einer MBR-Partitionstabelle geht nicht. Bitte das ganze Laufwerk nehmen.").into(),
            Self::NoRoot => tr("Bitte eine Partition für / wählen.").into(),
            Self::MountTwice { point } => tr!("{point} ist doppelt vergeben.", point = point),
            Self::PartitionMissing { path } => tr!("{path} ist nicht mehr da oder wurde geändert.", path = path),
            Self::NoEsp => tr("Dieser Rechner startet mit UEFI. Bitte die EFI-Systempartition für /boot/efi wählen.").into(),
            Self::NoBiosPartition => tr("Dieser Rechner startet mit BIOS. Auf dem Laufwerk mit GPT fehlt dafür eine BIOS-Startpartition von 1 MB.").into(),
            Self::RootNotFormatted => tr("Die Partition für / muss formatiert werden.").into(),
            Self::ManualEncryption => tr("Verschlüsselung gibt es nur, wenn Kosmos die Partitionen selbst anlegt.").into(),
            Self::SwapFileZfs => tr("Auf ZFS geht keine Auslagerungsdatei. Bitte zram wählen.").into(),
            Self::SwapSize => tr("Die Auslagerungsdatei muss zwischen 256 MB und 64 GB groß sein.").into(),
            Self::Unavailable { id } => tr!(
                "{name} ist nicht auf diesem Medium und braucht eine Internetverbindung.",
                name = catalog::get(id).map_or(id.as_str(), |e| e.title)
            ),
            Self::LowMemory { have } => tr!(
                "Der Rechner hat nur {have} Arbeitsspeicher. Der Desktop läuft damit langsam.",
                have = size_text(*have)
            ),
            Self::ShortPassword => tr("Das Passwort ist kurz. Besser sind mindestens 8 Zeichen.").into(),
            Self::MirrorSizes => tr("Die Laufwerke sind verschieden groß. Genutzt wird überall nur so viel wie auf dem kleinsten.").into(),
            Self::NoBrowser => tr("Es ist kein Browser ausgewählt.").into(),
        }
    }
}

const RESERVED: &[&str] = &[
    "root",
    "daemon",
    "bin",
    "sys",
    "sync",
    "games",
    "man",
    "lp",
    "mail",
    "news",
    "uucp",
    "proxy",
    "www-data",
    "backup",
    "list",
    "irc",
    "nobody",
    "sudo",
    "adm",
    "audio",
    "video",
    "users",
    "messagebus",
    "sshd",
    "admin",
    "orbit-greeter",
    "kosmos",
];

pub fn username_ok(s: &str) -> bool {
    let mut c = s.chars();
    s.len() <= 32
        && c.next().is_some_and(|c| c.is_ascii_lowercase())
        && c.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

pub fn hostname_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// `Moritz Nickel` becomes `moritz`.
pub fn suggest_username(full: &str) -> String {
    let mut out = String::new();
    for c in full
        .split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .flat_map(char::to_lowercase)
    {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            'é' | 'è' | 'ê' => out.push('e'),
            'á' | 'à' | 'â' => out.push('a'),
            c if c.is_ascii_lowercase() || (c.is_ascii_digit() && !out.is_empty()) => out.push(c),
            _ => {}
        }
    }
    out.truncate(32);
    out
}

/// A locale, layout, zone or interface name: harmless in any config file.
pub fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.contains("..")
        && !s.starts_with(['/', '-', '.'])
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.@/+:".contains(c))
}

pub fn ssh_key_ok(s: &str) -> bool {
    let mut f = s.split_whitespace();
    let kind = f.next().unwrap_or("");
    let body = f.next().unwrap_or("");
    let known = [
        "ssh-ed25519",
        "ssh-rsa",
        "ecdsa-sha2-",
        "sk-ssh-ed25519",
        "sk-ecdsa-sha2-",
    ];
    known.iter().any(|k| kind.starts_with(k))
        && body.len() >= 40
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
        && s.len() < 8192
        && !s.chars().any(char::is_control)
}

fn address_ok(a: &crate::plan::FixedAddress) -> bool {
    use std::net::IpAddr;
    let Some((ip, prefix)) = a.address.split_once('/') else {
        return false;
    };
    let (Ok(ip), Ok(prefix), Ok(gw)) = (
        ip.parse::<IpAddr>(),
        prefix.parse::<u8>(),
        a.gateway.parse::<IpAddr>(),
    ) else {
        return false;
    };
    let max = if ip.is_ipv4() { 32 } else { 128 };
    plain_name(&a.interface)
        && (1..=max).contains(&prefix)
        && ip.is_ipv4() == gw.is_ipv4()
        && a.dns.iter().all(|d| d.parse::<IpAddr>().is_ok())
}

/// Everything about language, place, network and people.
pub fn check_basics(plan: &Plan) -> Vec<Problem> {
    let mut out = Vec::new();
    if plan.version != PLAN_VERSION {
        out.push(Problem::Version);
    }
    if !plain_name(&plan.locale) || !["de", "en"].contains(&plan.language.as_str()) {
        out.push(Problem::Locale);
    }
    let variant = &plan.keyboard.variant;
    if !plain_name(&plan.keyboard.layout) || !(variant.is_empty() || plain_name(variant)) {
        out.push(Problem::Keyboard);
    }
    if !plain_name(&plan.timezone) {
        out.push(Problem::Timezone);
    }
    if plan.network.fixed.as_ref().is_some_and(|a| !address_ok(a)) {
        out.push(Problem::FixedAddress);
    }
    out
}

pub fn check_account(plan: &Plan, secrets: Option<&Secrets>) -> Vec<Problem> {
    let mut out = Vec::new();
    if !hostname_ok(&plan.hostname) {
        out.push(Problem::Hostname);
    }
    let a = &plan.account;
    if a.full_name.len() > 200
        || a.full_name.contains([':', ',', '='])
        || a.full_name.chars().any(char::is_control)
    {
        out.push(Problem::FullName);
    }
    if !username_ok(&a.username) {
        out.push(Problem::Username);
    } else if RESERVED.contains(&a.username.as_str()) {
        out.push(Problem::UsernameReserved);
    }
    let bad = |s: &str| s.is_empty() || s.contains(['\n', '\r', '\0']);
    if let Some(s) = secrets {
        if bad(&s.user) {
            out.push(Problem::UserPassword);
        } else if s.user.chars().count() < 8 {
            out.push(Problem::ShortPassword);
        }
        if plan.root_login && bad(&s.root) {
            out.push(Problem::RootPassword);
        }
    }
    if plan.ssh.server {
        if plan.ssh.keys.iter().any(|k| !ssh_key_ok(k)) {
            out.push(Problem::SshKey);
        }
        if !plan.ssh.passwords && plan.ssh.keys.is_empty() {
            out.push(Problem::SshNoWayIn);
        }
    }
    out
}

pub fn check_storage(plan: &Plan, m: &Machine, secrets: Option<&Secrets>) -> Vec<Problem> {
    let mut out = Vec::new();
    let st = &plan.storage;
    let zfs = st.filesystem == Filesystem::Zfs;
    if zfs {
        if !m.zfs {
            out.push(Problem::ZfsMissing);
        }
        if m.secure_boot {
            out.push(Problem::ZfsSecureBoot);
        }
    }
    let mut block = |r: &crate::plan::DiskRef| match m.disks.iter().find(|d| d.matches(r)) {
        None => out.push(Problem::DiskMissing {
            path: r.path.clone(),
        }),
        Some(d) => {
            if let Some(reason) = d.blocked() {
                out.push(Problem::DiskBlocked {
                    path: r.path.clone(),
                    reason: reason.to_owned(),
                });
            }
        }
    };
    match &st.target {
        Target::WholeDisks { disks } => {
            disks.iter().for_each(&mut block);
            let mut paths: Vec<_> = disks.iter().map(|d| &d.path).collect();
            paths.sort_unstable();
            paths.dedup();
            if disks.is_empty() {
                out.push(Problem::NoDisk);
            } else if paths.len() != disks.len() {
                out.push(Problem::DiskTwice);
            } else if !zfs && (st.raid != Raid::Single || disks.len() > 1) {
                out.push(Problem::RaidNeedsZfs);
            } else if zfs && !st.raid.accepts(disks.len()) {
                out.push(Problem::RaidDisks {
                    need: st.raid.min_disks() as u64,
                });
            }
            let sizes: Vec<u64> = disks.iter().map(|d| d.size).collect();
            if let (Some(a), Some(b)) = (sizes.iter().min(), sizes.iter().max()) {
                if b - a > GIB {
                    out.push(Problem::MirrorSizes);
                }
            }
        }
        Target::FreeSpace { disk } => {
            block(disk);
            if zfs {
                out.push(Problem::ZfsNeedsWholeDisks);
            }
        }
        Target::Manual { mounts } => {
            if zfs {
                out.push(Problem::ZfsNeedsWholeDisks);
            }
            if st.encrypt {
                out.push(Problem::ManualEncryption);
            }
            for p in MountPoint::ALL {
                if mounts.iter().filter(|m| m.point == p).count() > 1 {
                    out.push(Problem::MountTwice {
                        point: p.path().into(),
                    });
                }
            }
            for mount in mounts {
                let disk = m
                    .disks
                    .iter()
                    .find(|d| d.partitions.iter().any(|p| p.path == mount.partition));
                let part =
                    disk.and_then(|d| d.partitions.iter().find(|p| p.path == mount.partition));
                match (disk, part) {
                    (Some(d), Some(p))
                        if mount.partuuid.is_empty() || p.partuuid == mount.partuuid =>
                    {
                        if p.mounted || d.medium || d.read_only {
                            out.push(Problem::DiskBlocked {
                                path: p.path.clone(),
                                reason: d
                                    .blocked()
                                    .unwrap_or(orbit_i18n::mark("Wird gerade benutzt"))
                                    .to_owned(),
                            });
                        }
                        if mount.point == MountPoint::Root && p.size < layout::min_root(plan) {
                            out.push(Problem::TooSmall {
                                need: layout::min_root(plan),
                                have: p.size,
                            });
                        }
                    }
                    _ => out.push(Problem::PartitionMissing {
                        path: mount.partition.clone(),
                    }),
                }
            }
            match mounts.iter().find(|m| m.point == MountPoint::Root) {
                None => out.push(Problem::NoRoot),
                Some(r) if !r.format => out.push(Problem::RootNotFormatted),
                _ => {}
            }
            if m.uefi && !mounts.iter().any(|m| m.point == MountPoint::Efi) {
                out.push(Problem::NoEsp);
            }
            let start = [MountPoint::Boot, MountPoint::Root]
                .iter()
                .find_map(|p| mounts.iter().find(|m| m.point == *p));
            let disk = start.and_then(|s| {
                m.disks
                    .iter()
                    .find(|d| d.partitions.iter().any(|p| p.path == s.partition))
            });
            if !m.uefi
                && disk.is_some_and(|d| {
                    d.table == "gpt"
                        && !d
                            .partitions
                            .iter()
                            .any(|p| p.parttype.eq_ignore_ascii_case(TYPE_BIOS))
                })
            {
                out.push(Problem::NoBiosPartition);
            }
        }
    }
    if out.iter().all(Problem::is_warning) {
        match layout::compute(plan, &m.disks, m.uefi) {
            Ok(_) => {}
            Err(LayoutError::NoDisk) => out.push(Problem::NoDisk),
            Err(LayoutError::DiskMissing(path)) => out.push(Problem::DiskMissing { path }),
            Err(LayoutError::TooSmall { need, have }) => out.push(Problem::TooSmall { need, have }),
            Err(LayoutError::NoGap) => out.push(Problem::NoGap),
            Err(LayoutError::TableFull) => out.push(Problem::TableFull),
            Err(LayoutError::Unsupported) => out.push(Problem::Unsupported),
        }
    }
    if st.encrypt
        && secrets.is_some_and(|s| s.disk.chars().count() < 8 || s.disk.contains(['\n', '\0']))
    {
        out.push(Problem::DiskPassword);
    }
    match plan.swap {
        Swap::File { .. } if zfs => out.push(Problem::SwapFileZfs),
        Swap::File { mib } if !(256..=65536).contains(&mib) => out.push(Problem::SwapSize),
        _ => {}
    }
    out
}

pub fn check_software(plan: &Plan, m: &Machine) -> Vec<Problem> {
    let mut out = Vec::new();
    for id in plan
        .browsers
        .iter()
        .chain(&plan.apps)
        .chain(&plan.components)
    {
        if catalog::get(id).is_none() || !m.available(id) {
            out.push(Problem::Unavailable { id: id.clone() });
        }
    }
    if plan.profile == Profile::Desktop {
        if plan.browsers.is_empty() {
            out.push(Problem::NoBrowser);
        }
        if m.memory < 3 * GIB {
            out.push(Problem::LowMemory { have: m.memory });
        }
    }
    out
}

/// The whole plan. Without `secrets`, passwords are not looked at.
pub fn check(plan: &Plan, m: &Machine, secrets: Option<&Secrets>) -> Vec<Problem> {
    let mut out = check_basics(plan);
    out.extend(check_software(plan, m));
    out.extend(check_storage(plan, m, secrets));
    out.extend(check_account(plan, secrets));
    out
}

pub fn blocks(problems: &[Problem]) -> bool {
    problems.iter().any(|p| !p.is_warning())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::plan::{sample, DiskRef, FixedAddress, Mount, Storage};

    fn machine() -> Machine {
        demo::machine()
    }

    fn plan(m: &Machine) -> Plan {
        let mut p = sample();
        p.storage.target = Target::WholeDisks {
            disks: vec![m.disks[0].reference()],
        };
        p
    }

    fn secrets() -> Secrets {
        Secrets {
            user: "langgenug".into(),
            root: String::new(),
            disk: "passphrase".into(),
        }
    }

    #[test]
    fn a_good_plan_passes() {
        let m = machine();
        assert_eq!(check(&plan(&m), &m, Some(&secrets())), []);
    }

    #[test]
    fn the_medium_is_never_a_target() {
        let m = machine();
        let medium = m.disks.iter().find(|d| d.medium).map(|d| d.reference());
        let mut p = plan(&m);
        p.storage.target = Target::WholeDisks {
            disks: medium.into_iter().collect(),
        };
        assert!(matches!(
            check(&p, &m, None)[0],
            Problem::DiskBlocked { .. }
        ));
    }

    #[test]
    fn a_mirror_needs_two_disks_and_zfs() {
        let m = machine();
        let mut p = plan(&m);
        p.storage = Storage {
            target: Target::WholeDisks {
                disks: vec![m.disks[0].reference()],
            },
            filesystem: Filesystem::Zfs,
            raid: Raid::Mirror,
            encrypt: false,
        };
        assert_eq!(check(&p, &m, None), [Problem::RaidDisks { need: 2 }]);
        p.storage.target = Target::WholeDisks {
            disks: vec![m.disks[0].reference(), m.disks[1].reference()],
        };
        assert!(!blocks(&check(&p, &m, None)));
        p.storage.filesystem = Filesystem::Ext4;
        assert_eq!(check(&p, &m, None).last(), Some(&Problem::RaidNeedsZfs));
        p.storage.target = Target::WholeDisks {
            disks: vec![m.disks[0].reference(), m.disks[0].reference()],
        };
        assert_eq!(check(&p, &m, None), [Problem::DiskTwice]);
    }

    #[test]
    fn zfs_and_secure_boot_do_not_mix() {
        let mut m = machine();
        m.secure_boot = true;
        let mut p = plan(&m);
        assert!(!blocks(&check(&p, &m, None)));
        p.storage.filesystem = Filesystem::Zfs;
        assert_eq!(check(&p, &m, None), [Problem::ZfsSecureBoot]);
    }

    #[test]
    fn a_vanished_disk_is_noticed() {
        let m = machine();
        let mut p = plan(&m);
        p.storage.target = Target::WholeDisks {
            disks: vec![DiskRef {
                serial: "someone else".into(),
                ..m.disks[0].reference()
            }],
        };
        assert!(matches!(
            check(&p, &m, None)[0],
            Problem::DiskMissing { .. }
        ));
    }

    #[test]
    fn manual_mounts() {
        let m = machine();
        let mut p = plan(&m);
        let d = m
            .disks
            .iter()
            .find(|d| d.partitions.len() > 2)
            .cloned()
            .unwrap_or_default();
        let mount = |i: usize, point, format| Mount {
            partition: d.partitions[i].path.clone(),
            partuuid: d.partitions[i].partuuid.clone(),
            point,
            format,
        };
        p.storage.target = Target::Manual {
            mounts: vec![mount(2, MountPoint::Root, true)],
        };
        assert_eq!(check(&p, &m, None), [Problem::NoEsp]);
        p.storage.target = Target::Manual {
            mounts: vec![
                mount(2, MountPoint::Root, true),
                mount(0, MountPoint::Efi, false),
            ],
        };
        assert_eq!(check(&p, &m, None), []);
        p.storage.target = Target::Manual {
            mounts: vec![
                mount(2, MountPoint::Root, false),
                mount(0, MountPoint::Efi, false),
            ],
        };
        assert_eq!(check(&p, &m, None), [Problem::RootNotFormatted]);
    }

    #[test]
    fn names() {
        for good in ["moritz", "m", "a-b_c9"] {
            assert!(username_ok(good), "{good}");
        }
        for bad in ["", "Moritz", "9a", "a b", "a:b", "ä", "-a", "a\n"] {
            assert!(!username_ok(bad), "{bad}");
        }
        assert!(
            hostname_ok("pinkstar-1")
                && !hostname_ok("-x")
                && !hostname_ok("a.b")
                && !hostname_ok("")
        );
        assert_eq!(suggest_username("Jörg Müller"), "joerg");
        assert_eq!(suggest_username("  "), "");
        assert!(
            plain_name("Europe/Berlin")
                && !plain_name("../etc")
                && !plain_name("a;b")
                && !plain_name("/x")
        );
    }

    #[test]
    fn ssh_and_addresses() {
        let key = format!("ssh-ed25519 {} moritz@pc", "A".repeat(68));
        assert!(ssh_key_ok(&key));
        assert!(
            !ssh_key_ok("ssh-ed25519")
                && !ssh_key_ok(&format!("{key}\nx"))
                && !ssh_key_ok("-----BEGIN")
        );
        let mut a = FixedAddress {
            interface: "eth0".into(),
            address: "192.168.1.10/24".into(),
            gateway: "192.168.1.1".into(),
            dns: vec!["9.9.9.9".into()],
        };
        assert!(address_ok(&a));
        a.gateway = "fe80::1".into();
        assert!(!address_ok(&a));
        a.address = "192.168.1.10".into();
        assert!(!address_ok(&a));
        let m = machine();
        let mut p = plan(&m);
        p.ssh.server = true;
        assert_eq!(check(&p, &m, None), [Problem::SshNoWayIn]);
    }

    #[test]
    fn passwords() {
        let m = machine();
        let mut p = plan(&m);
        p.storage.encrypt = true;
        p.root_login = true;
        let s = Secrets {
            user: "kurz".into(),
            root: String::new(),
            disk: "kurz".into(),
        };
        assert_eq!(
            check(&p, &m, Some(&s)),
            [
                Problem::DiskPassword,
                Problem::ShortPassword,
                Problem::RootPassword
            ]
        );
    }
}

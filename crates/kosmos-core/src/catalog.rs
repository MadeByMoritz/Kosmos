// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What can be installed besides the base system. The build of the ISO
//! reads its package lists from here (`kosmosd --catalog`), so the medium
//! always carries exactly what the installer offers.

use orbit_i18n::mark;

use crate::plan::{Plan, Profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Browser,
    App,
    Component,
    /// Not a choice of its own; follows from other decisions.
    Internal,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub id: &'static str,
    pub kind: Kind,
    pub title: &'static str,
    pub about: &'static str,
    pub packages: &'static [&'static str],
    /// Added when the system language is German.
    pub german: &'static [&'static str],
    pub desktop: Offer,
    pub server: Offer,
    /// Take the recommended packages too.
    pub recommends: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Not offered for this kind of system.
    No,
    Off,
    On,
    /// Part of every such system.
    Always,
}

impl Entry {
    pub fn offer(&self, profile: Profile) -> Offer {
        match profile {
            Profile::Desktop => self.desktop,
            Profile::Server => self.server,
        }
    }
}

macro_rules! entry {
    ($id:literal, $kind:ident, $title:expr, $about:expr, [$($p:literal),*], [$($g:literal),*], $d:ident, $s:ident, $r:literal) => {
        Entry { id: $id, kind: Kind::$kind, title: $title, about: $about, packages: &[$($p),*],
            german: &[$($g),*], desktop: Offer::$d, server: Offer::$s, recommends: $r }
    };
}

pub const ENTRIES: &[Entry] = &[
    // Browsers
    entry!(
        "firefox",
        Browser,
        "Firefox",
        mark("Firefox ESR von Mozilla, mit Sicherheitsupdates von Debian"),
        ["firefox-esr"],
        ["firefox-esr-l10n-de"],
        On,
        No,
        false
    ),
    entry!(
        "chromium",
        Browser,
        "Chromium",
        mark("Freier Browser, mit Sicherheitsupdates von Debian"),
        ["chromium", "chromium-sandbox"],
        ["chromium-l10n"],
        Off,
        No,
        false
    ),
    // Programs
    entry!(
        "office",
        App,
        "LibreOffice",
        mark("Texte, Tabellen und Präsentationen"),
        [
            "libreoffice-writer",
            "libreoffice-calc",
            "libreoffice-impress",
            "libreoffice-gtk3"
        ],
        ["libreoffice-l10n-de"],
        On,
        No,
        false
    ),
    entry!(
        "mail",
        App,
        "Thunderbird",
        mark("E-Mail, Kalender und Kontakte"),
        ["thunderbird"],
        ["thunderbird-l10n-de"],
        Off,
        No,
        false
    ),
    entry!(
        "media",
        App,
        "VLC",
        mark("Spielt fast jede Video- und Musikdatei"),
        [
            "vlc-bin",
            "vlc-plugin-base",
            "vlc-plugin-qt",
            "vlc-plugin-video-output",
            "vlc-l10n"
        ],
        [],
        On,
        No,
        false
    ),
    entry!(
        "images",
        App,
        "GIMP",
        mark("Bildbearbeitung"),
        ["gimp"],
        [],
        Off,
        No,
        false
    ),
    entry!(
        "printing",
        App,
        mark("Drucken"),
        mark("Druckdienst CUPS mit Treibern, auch für Drucker im Netzwerk"),
        [
            "cups",
            "cups-client",
            "cups-filters",
            "cups-pk-helper",
            "ipp-usb",
            "openprinting-ppds",
            "foomatic-db-compressed-ppds",
            "avahi-daemon",
            "libnss-mdns"
        ],
        [],
        On,
        No,
        false
    ),
    entry!(
        "neo",
        App,
        "MoritzEdit Neo",
        mark("Grafischer Editor von PinkStarOS"),
        ["moritzedit-neo"],
        [],
        On,
        No,
        false
    ),
    entry!(
        "starsync",
        App,
        "StarSync",
        mark("Android-Telefon verbinden: Benachrichtigungen, Dateien, Bildschirm"),
        ["starsync"],
        [],
        On,
        No,
        false
    ),
    entry!(
        "tools",
        App,
        mark("Werkzeuge für die Konsole"),
        "git, htop, tmux, rsync, curl, dnsutils",
        [
            "git",
            "htop",
            "tmux",
            "rsync",
            "curl",
            "bind9-dnsutils",
            "unzip"
        ],
        [],
        Off,
        On,
        false
    ),
    entry!(
        "build",
        App,
        mark("Programmieren"),
        "gcc, make, Python 3, pkg-config",
        ["build-essential", "pkg-config", "python3-venv", "git"],
        [],
        Off,
        Off,
        false
    ),
    entry!(
        "containers",
        App,
        "Docker",
        mark("Container, mit Compose"),
        ["docker.io", "docker-compose", "docker-cli"],
        [],
        Off,
        Off,
        false
    ),
    // Parts of PinkStarOS
    entry!(
        "orbit",
        Component,
        "Orbit",
        mark("Der Desktop von PinkStarOS mit Anmeldung, Einstellungen und Programmen"),
        [
            "orbit-desktop",
            "bluez-obexd",
            "fonts-noto-color-emoji",
            "fonts-noto-core",
            "iio-sensor-proxy",
            "libspa-0.2-bluetooth",
            "pipewire-alsa",
            "rtkit",
            "speech-dispatcher-espeak-ng",
            "switcheroo-control",
            "systemd-resolved",
            "xdg-desktop-portal-gtk",
            "xdg-utils",
            "libgl1-mesa-dri",
            "mesa-vulkan-drivers",
            "mesa-va-drivers",
            "network-manager",
            "wpasupplicant",
            "modemmanager",
            "alsa-ucm-conf",
            "firmware-sof-signed",
            "libpam-systemd",
            "python3"
        ],
        [],
        Always,
        No,
        false
    ),
    entry!(
        "daybreak",
        Component,
        "Daybreak",
        mark("Führt bei der ersten Anmeldung durch die Einrichtung"),
        ["daybreak"],
        [],
        Always,
        No,
        false
    ),
    entry!(
        "pinkpkg",
        Component,
        "PinkPkg",
        mark("Paketverwaltung für Debian und PinkStarOS"),
        ["pinkpkg"],
        [],
        Always,
        Always,
        false
    ),
    entry!(
        "sputnik",
        Component,
        "Sputnik",
        mark("Startmenü und Startbild von PinkStarOS"),
        ["sputnik-grub", "sputnik-splash"],
        [],
        Always,
        On,
        false
    ),
    entry!(
        "zenit",
        Component,
        "Zenit",
        mark("Erkennt Hardware und findet Treiber und Firmware"),
        ["zenit"],
        [],
        On,
        Off,
        false
    ),
    entry!(
        "sanctuary",
        Component,
        "Sanctuary",
        mark("Wiederherstellungspunkte, Sicherungen und Rettungssystem"),
        ["sanctuary", "sanctuary-orbit"],
        [],
        On,
        No,
        true
    ),
    entry!(
        "mzed",
        Component,
        "MoritzEdit",
        mark("Dateimanager und Editor fürs Terminal (mzed)"),
        ["mzed"],
        [],
        On,
        On,
        false
    ),
    // Follows from other decisions
    entry!(
        "ssh",
        Internal,
        "OpenSSH",
        "",
        ["openssh-server"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "bios",
        Internal,
        "GRUB (BIOS)",
        "",
        ["grub-pc"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "uefi",
        Internal,
        "GRUB (UEFI)",
        "",
        ["grub-efi-amd64", "efibootmgr"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "secure-boot",
        Internal,
        "Secure Boot",
        "",
        ["grub-efi-amd64-signed", "shim-signed", "mokutil"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "zfs",
        Internal,
        "ZFS",
        "",
        [
            "zfs-dkms",
            "zfsutils-linux",
            "zfs-initramfs",
            "zfs-zed",
            "linux-headers-amd64"
        ],
        [],
        No,
        No,
        false
    ),
    entry!(
        "btrfs",
        Internal,
        "Btrfs",
        "",
        ["btrfs-progs"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "luks",
        Internal,
        "LUKS",
        "",
        ["cryptsetup", "cryptsetup-initramfs"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "zram",
        Internal,
        "zram",
        "",
        ["systemd-zram-generator"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "os-prober",
        Internal,
        "os-prober",
        "",
        ["os-prober", "ntfs-3g"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "updates",
        Internal,
        "unattended-upgrades",
        "",
        ["unattended-upgrades"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "guest",
        Internal,
        "QEMU Guest Agent",
        "",
        ["qemu-guest-agent"],
        [],
        No,
        No,
        false
    ),
    entry!(
        "server-net",
        Internal,
        "systemd-resolved",
        "",
        ["systemd-resolved", "systemd-timesyncd"],
        [],
        No,
        No,
        false
    ),
];

pub fn get(id: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.id == id)
}

/// The entries of one kind on offer for a profile.
pub fn offered(kind: Kind, profile: Profile) -> impl Iterator<Item = &'static Entry> {
    ENTRIES
        .iter()
        .filter(move |e| e.kind == kind && e.offer(profile) != Offer::No)
}

pub fn defaults(kind: Kind, profile: Profile) -> Vec<String> {
    offered(kind, profile)
        .filter(|e| matches!(e.offer(profile), Offer::On | Offer::Always))
        .map(|e| e.id.to_owned())
        .collect()
}

/// Facts about the machine that decide about packages.
#[derive(Debug, Clone, Copy, Default)]
pub struct Situation {
    pub uefi: bool,
    pub other_systems: bool,
    pub qemu: bool,
}

/// Every entry `plan` installs, each once, in the order of the catalog.
pub fn chosen(plan: &Plan, s: Situation) -> Vec<&'static Entry> {
    use crate::plan::{Filesystem, Swap};
    let zfs = plan.storage.filesystem == Filesystem::Zfs;
    let mut internal: Vec<&str> = Vec::new();
    let mut want = |on: bool, id: &'static str| {
        if on {
            internal.push(id);
        }
    };
    want(plan.ssh.server, "ssh");
    want(!s.uefi, "bios");
    want(s.uefi, "uefi");
    // The signed GRUB cannot read ZFS, and grub-install would pick it.
    want(s.uefi && !zfs, "secure-boot");
    want(zfs, "zfs");
    want(plan.storage.filesystem == Filesystem::Btrfs, "btrfs");
    want(plan.storage.encrypt && !zfs, "luks");
    want(plan.swap == Swap::Zram, "zram");
    want(s.other_systems, "os-prober");
    want(plan.auto_updates, "updates");
    want(s.qemu, "guest");
    want(plan.profile == Profile::Server, "server-net");
    ENTRIES
        .iter()
        .filter(|e| match e.kind {
            Kind::Internal => internal.contains(&e.id),
            _ => {
                let listed = match e.kind {
                    Kind::Browser => &plan.browsers,
                    Kind::App => &plan.apps,
                    _ => &plan.components,
                };
                match e.offer(plan.profile) {
                    Offer::No => false,
                    Offer::Always => true,
                    _ => listed.iter().any(|i| i == e.id),
                }
            }
        })
        .collect()
}

/// The Debian packages of `entries` for a language, without repeats.
pub fn packages(entries: &[&'static Entry], german: bool, desktop: bool) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for e in entries {
        for p in e.packages.iter().chain(if german { e.german } else { &[] }) {
            // The graphical half of Sanctuary needs the desktop.
            if !out.contains(p) && (desktop || !p.contains("orbit")) {
                out.push(p);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{sample, Filesystem};

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = ENTRIES.iter().map(|e| e.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ENTRIES.len());
    }

    #[test]
    fn a_server_has_no_desktop() {
        let mut p = sample();
        p.profile = Profile::Server;
        p.components = defaults(Kind::Component, Profile::Server);
        // A leftover choice from the desktop does not slip through.
        p.browsers = vec!["firefox".into()];
        p.components.push("orbit".into());
        let list = packages(&chosen(&p, Situation::default()), true, false);
        assert!(list.contains(&"pinkpkg") && list.contains(&"grub-pc"));
        assert!(!list
            .iter()
            .any(|p| p.contains("orbit") || p.contains("firefox")));
    }

    #[test]
    fn zfs_boots_without_the_signed_grub() {
        let mut p = sample();
        let uefi = Situation {
            uefi: true,
            ..Situation::default()
        };
        assert!(packages(&chosen(&p, uefi), true, true).contains(&"shim-signed"));
        p.storage.filesystem = Filesystem::Zfs;
        let list = packages(&chosen(&p, uefi), true, true);
        assert!(list.contains(&"zfs-initramfs") && !list.contains(&"shim-signed"));
        assert!(list.contains(&"orbit-desktop") && list.contains(&"firefox-esr-l10n-de"));
    }
}

// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The installation plan: every decision of the user, as data.
//!
//! The plan never holds a password. Those travel separately as
//! [`Secrets`], so a plan may be shown, logged and saved.

use serde::{Deserialize, Serialize};

pub const PLAN_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub version: u32,
    /// Language of the installer and of the installed system: `de` or `en`.
    pub language: String,
    pub locale: String,
    pub keyboard: Keyboard,
    pub timezone: String,
    pub hostname: String,
    #[serde(default)]
    pub network: Network,
    pub profile: Profile,
    pub storage: Storage,
    pub account: Account,
    #[serde(default)]
    pub root_login: bool,
    #[serde(default)]
    pub ssh: Ssh,
    #[serde(default)]
    pub browsers: Vec<String>,
    #[serde(default)]
    pub apps: Vec<String>,
    #[serde(default)]
    pub components: Vec<String>,
    #[serde(default)]
    pub swap: Swap,
    /// Install security updates of Debian on their own.
    #[serde(default)]
    pub auto_updates: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keyboard {
    pub layout: String,
    #[serde(default)]
    pub variant: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Network {
    /// `None` is DHCP and router advertisements.
    #[serde(default)]
    pub fixed: Option<FixedAddress>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedAddress {
    pub interface: String,
    /// With prefix length: `192.168.1.10/24`.
    pub address: String,
    pub gateway: String,
    #[serde(default)]
    pub dns: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Profile {
    /// PinkStarOS with the Orbit desktop.
    Desktop,
    /// PinkStarOS without a desktop, as small as a minimal Debian.
    Server,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storage {
    pub target: Target,
    pub filesystem: Filesystem,
    /// Only for ZFS on whole disks.
    #[serde(default)]
    pub raid: Raid,
    /// LUKS2 for ext4 and Btrfs, native encryption for ZFS.
    #[serde(default)]
    pub encrypt: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind", deny_unknown_fields)]
pub enum Target {
    /// Everything on these disks is deleted.
    WholeDisks { disks: Vec<DiskRef> },
    /// The largest unpartitioned gap of one disk; other systems stay.
    FreeSpace { disk: DiskRef },
    /// Existing partitions, as assigned by the user.
    Manual { mounts: Vec<Mount> },
}

/// Names one disk so that it can be recognised again. All parts are
/// compared right before the first write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiskRef {
    pub path: String,
    #[serde(default)]
    pub serial: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    pub partition: String,
    /// PARTUUID at the time of planning, checked again before writing.
    #[serde(default)]
    pub partuuid: String,
    pub point: MountPoint,
    pub format: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MountPoint {
    #[serde(rename = "/")]
    Root,
    #[serde(rename = "/boot")]
    Boot,
    #[serde(rename = "/boot/efi")]
    Efi,
    #[serde(rename = "/home")]
    Home,
}

impl MountPoint {
    pub const ALL: [MountPoint; 4] = [Self::Root, Self::Boot, Self::Efi, Self::Home];

    pub fn path(self) -> &'static str {
        match self {
            Self::Root => "/",
            Self::Boot => "/boot",
            Self::Efi => "/boot/efi",
            Self::Home => "/home",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Filesystem {
    Ext4,
    Btrfs,
    Zfs,
}

impl Filesystem {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ext4 => "ext4",
            Self::Btrfs => "Btrfs",
            Self::Zfs => "ZFS",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Raid {
    #[default]
    Single,
    Mirror,
    Raid10,
    Raidz1,
    Raidz2,
}

impl Raid {
    pub const ALL: [Raid; 5] = [
        Self::Single,
        Self::Mirror,
        Self::Raid10,
        Self::Raidz1,
        Self::Raidz2,
    ];

    pub fn min_disks(self) -> usize {
        match self {
            Self::Single => 1,
            Self::Mirror => 2,
            Self::Raidz1 => 3,
            Self::Raid10 | Self::Raidz2 => 4,
        }
    }

    /// Whether `n` disks fit this level.
    pub fn accepts(self, n: usize) -> bool {
        match self {
            Self::Single => n == 1,
            Self::Raid10 => n >= 4 && n.is_multiple_of(2),
            _ => n >= self.min_disks(),
        }
    }

    /// Usable space for `n` disks whose smallest holds `smallest` bytes.
    pub fn usable(self, n: usize, smallest: u64) -> u64 {
        let n = n as u64;
        match self {
            Self::Single | Self::Mirror => smallest,
            Self::Raid10 => smallest * (n / 2),
            Self::Raidz1 => smallest * n.saturating_sub(1),
            Self::Raidz2 => smallest * n.saturating_sub(2),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Account {
    pub full_name: String,
    pub username: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ssh {
    pub server: bool,
    /// Log in with a password. Keys always work.
    #[serde(default)]
    pub passwords: bool,
    #[serde(default)]
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind", deny_unknown_fields)]
pub enum Swap {
    /// Compressed swap in memory.
    #[default]
    Zram,
    File {
        mib: u32,
    },
    None,
}

/// Passwords. They leave the front end once and are never logged.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secrets {
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub root: String,
    #[serde(default)]
    pub disk: String,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secrets(…)")
    }
}

impl Drop for Secrets {
    fn drop(&mut self) {
        for s in [&mut self.user, &mut self.root, &mut self.disk] {
            // Overwrite before the memory is given back.
            let n = s.len();
            s.clear();
            s.extend(std::iter::repeat_n('\0', n));
            std::hint::black_box(&*s);
        }
    }
}

impl Plan {
    pub fn is_zfs(&self) -> bool {
        self.storage.filesystem == Filesystem::Zfs
    }

    /// A digest that changes with every change of the plan. It ties the
    /// confirmation of the user to exactly the plan on the screen.
    pub fn fingerprint(&self) -> String {
        let text = serde_json::to_string(self).unwrap_or_default();
        digest(text.as_bytes())
    }
}

/// FNV-1a over 128 bits. It only detects changes; it is no protection
/// against someone who wants a collision, and does not have to be.
pub fn digest(data: &[u8]) -> String {
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in data {
        h ^= u128::from(*b);
        h = h.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    format!("{h:032x}")
}

#[cfg(test)]
pub(crate) fn sample() -> Plan {
    Plan {
        version: PLAN_VERSION,
        language: "de".into(),
        locale: "de_DE.UTF-8".into(),
        keyboard: Keyboard {
            layout: "de".into(),
            variant: String::new(),
        },
        timezone: "Europe/Berlin".into(),
        hostname: "pinkstar".into(),
        network: Network::default(),
        profile: Profile::Desktop,
        storage: Storage {
            target: Target::WholeDisks {
                disks: vec![DiskRef {
                    path: "/dev/sda".into(),
                    serial: "S1".into(),
                    size: 256_000_000_000,
                }],
            },
            filesystem: Filesystem::Ext4,
            raid: Raid::Single,
            encrypt: false,
        },
        account: Account {
            full_name: "Moritz".into(),
            username: "moritz".into(),
        },
        root_login: false,
        ssh: Ssh::default(),
        browsers: vec!["firefox".into()],
        apps: Vec::new(),
        components: Vec::new(),
        swap: Swap::Zram,
        auto_updates: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_survives_json() {
        let p = sample();
        let text = serde_json::to_string(&p).unwrap_or_default();
        assert_eq!(serde_json::from_str::<Plan>(&text).ok(), Some(p));
    }

    #[test]
    fn every_change_changes_the_fingerprint() {
        let a = sample();
        let mut b = a.clone();
        assert_eq!(a.fingerprint(), b.fingerprint());
        b.hostname.push('x');
        assert_ne!(a.fingerprint(), b.fingerprint());
    }

    #[test]
    fn raid_levels() {
        assert!(Raid::Mirror.accepts(2) && Raid::Mirror.accepts(3) && !Raid::Mirror.accepts(1));
        assert!(Raid::Raid10.accepts(4) && !Raid::Raid10.accepts(5));
        assert!(Raid::Single.accepts(1) && !Raid::Single.accepts(2));
        assert_eq!(Raid::Mirror.usable(2, 100), 100);
        assert_eq!(Raid::Raidz1.usable(3, 100), 200);
        assert_eq!(Raid::Raidz2.usable(5, 100), 300);
        assert_eq!(Raid::Raid10.usable(4, 100), 200);
    }

    #[test]
    fn secrets_do_not_show() {
        let mut s = Secrets::default();
        s.user.push_str("geheim");
        assert!(!format!("{s:?}").contains("geheim"));
    }

    #[test]
    fn unknown_fields_are_refused() {
        let mut v = serde_json::to_value(sample()).unwrap_or_default();
        v["shell"] = "rm -rf /".into();
        assert!(serde_json::from_value::<Plan>(v).is_err());
    }
}

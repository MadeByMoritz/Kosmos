// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The contents of the configuration files of the new system. Pure
//! functions, so tests see exactly what ends up on the disk.

use kosmos_core::plan::{FixedAddress, Keyboard, Plan, Swap};

pub const ROOT_DATASET: &str = "ROOT/pinkstaros";
pub const LUKS_NAME: &str = "pinkstar_crypt";

/// The two ZFS pools: one GRUB can read for `/boot`, one for the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pools {
    pub root: String,
    pub boot: String,
}

impl Pools {
    pub fn root_dataset(&self) -> String {
        format!("{}/{ROOT_DATASET}", self.root)
    }

    pub fn boot_dataset(&self) -> String {
        format!("{}/BOOT/pinkstaros", self.boot)
    }
}

/// One line of `/etc/fstab`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsEntry {
    pub source: String,
    pub point: String,
    pub fstype: String,
    pub options: String,
    pub pass: u8,
}

impl FsEntry {
    pub fn new(
        source: impl Into<String>,
        point: &str,
        fstype: &str,
        options: &str,
        pass: u8,
    ) -> Self {
        Self {
            source: source.into(),
            point: point.into(),
            fstype: fstype.into(),
            options: options.into(),
            pass,
        }
    }
}

pub fn fstab(entries: &[FsEntry]) -> String {
    let mut s = String::from("# /etc/fstab, written by Kosmos\n# <source> <mount point> <type> <options> <dump> <pass>\n");
    for e in entries {
        s.push_str(&format!(
            "{} {} {} {} 0 {}\n",
            e.source, e.point, e.fstype, e.options, e.pass
        ));
    }
    s
}

pub fn hosts(hostname: &str) -> String {
    format!(
        "127.0.0.1\tlocalhost\n127.0.1.1\t{hostname}\n\n::1\t\tlocalhost ip6-localhost ip6-loopback\nff02::1\t\tip6-allnodes\nff02::2\t\tip6-allrouters\n"
    )
}

pub fn keyboard(k: &Keyboard) -> String {
    format!(
        "# KEYBOARD CONFIGURATION FILE\n# Consult the keyboard(5) manual page.\n\nXKBMODEL=\"pc105\"\nXKBLAYOUT=\"{}\"\nXKBVARIANT=\"{}\"\nXKBOPTIONS=\"\"\n\nBACKSPACE=\"guess\"\n",
        k.layout, k.variant
    )
}

/// The chosen locale plus US English, which many programs fall back to.
pub fn locale_gen(locale: &str) -> String {
    let mut s = format!("{locale} UTF-8\n");
    if locale != "en_US.UTF-8" {
        s.push_str("en_US.UTF-8 UTF-8\n");
    }
    s
}

pub fn sshd(passwords: bool) -> String {
    format!(
        "# Written by Kosmos.\nPasswordAuthentication {}\nKbdInteractiveAuthentication no\nPermitRootLogin prohibit-password\n",
        if passwords { "yes" } else { "no" }
    )
}

pub fn zram() -> &'static str {
    "# Written by Kosmos: compressed swap in memory.\n[zram0]\nzram-size = min(ram / 2, 8192)\ncompression-algorithm = zstd\n"
}

/// The read cache of ZFS may take a quarter of the memory. Without a limit
/// it takes nearly everything and gives it back only slowly.
pub fn zfs_options(memory: u64) -> String {
    let max = (memory / 4).clamp(256 << 20, 32 << 30);
    format!("# Written by Kosmos: memory for the ZFS read cache in bytes.\noptions zfs zfs_arc_max={max}\n")
}

/// `systemd-networkd` for servers.
pub fn networkd(fixed: Option<&FixedAddress>) -> String {
    match fixed {
        None => "# Written by Kosmos.\n[Match]\nType=ether\nKind=!*\n\n[Network]\nDHCP=yes\nIPv6AcceptRA=yes\nMulticastDNS=yes\n".into(),
        Some(a) => {
            let mut s = format!(
                "# Written by Kosmos.\n[Match]\nName={}\n\n[Network]\nAddress={}\nGateway={}\n",
                a.interface, a.address, a.gateway
            );
            for d in &a.dns {
                s.push_str(&format!("DNS={d}\n"));
            }
            s
        }
    }
}

/// A NetworkManager profile for the desktop.
pub fn nm_fixed(a: &FixedAddress) -> String {
    let v4 = a.gateway.contains('.');
    let dns = |want_v4: bool| -> String {
        let list: String = a
            .dns
            .iter()
            .filter(|d| d.contains('.') == want_v4)
            .map(|d| format!("{d};"))
            .collect();
        if list.is_empty() {
            String::new()
        } else {
            format!("dns={list}\n")
        }
    };
    let section = |name: &str, mine: bool, want_v4: bool| {
        if mine {
            format!(
                "[{name}]\nmethod=manual\naddress1={},{}\n{}",
                a.address,
                a.gateway,
                dns(want_v4)
            )
        } else {
            format!("[{name}]\nmethod=auto\n{}", dns(want_v4))
        }
    };
    format!(
        "[connection]\nid={0}\ntype=ethernet\ninterface-name={0}\nautoconnect=true\n\n{1}\n{2}",
        a.interface,
        section("ipv4", v4, true),
        section("ipv6", !v4, false)
    )
}

pub fn auto_upgrades() -> &'static str {
    "APT::Periodic::Update-Package-Lists \"1\";\nAPT::Periodic::Unattended-Upgrade \"1\";\n"
}

/// `/etc/default/grub.d/kosmos.cfg`
pub fn grub(pools: Option<&Pools>, other_systems: bool) -> String {
    let mut s = String::from("# Written by Kosmos.\n");
    if let Some(p) = pools {
        s.push_str(&format!(
            "GRUB_CMDLINE_LINUX=\"$GRUB_CMDLINE_LINUX root=ZFS={}\"\n",
            p.root_dataset()
        ));
    }
    if other_systems {
        s.push_str("GRUB_DISABLE_OS_PROBER=false\n");
    }
    s
}

pub fn swap_entry(plan: &Plan) -> Option<FsEntry> {
    match plan.swap {
        Swap::File { .. } => Some(FsEntry::new("/swapfile", "none", "swap", "sw", 0)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_address_in_both_worlds() {
        let a = FixedAddress {
            interface: "enp1s0".into(),
            address: "10.0.0.5/24".into(),
            gateway: "10.0.0.1".into(),
            dns: vec!["10.0.0.1".into(), "2620:fe::fe".into()],
        };
        let n = networkd(Some(&a));
        assert!(
            n.contains("Name=enp1s0\n")
                && n.contains("Address=10.0.0.5/24\n")
                && n.matches("DNS=").count() == 2
        );
        let k = nm_fixed(&a);
        assert!(k.contains("[ipv4]\nmethod=manual\naddress1=10.0.0.5/24,10.0.0.1\ndns=10.0.0.1;\n"));
        assert!(k.contains("[ipv6]\nmethod=auto\ndns=2620:fe::fe;\n"));
        assert!(networkd(None).contains("DHCP=yes"));
    }

    #[test]
    fn small_files() {
        assert_eq!(locale_gen("de_DE.UTF-8").lines().count(), 2);
        assert_eq!(locale_gen("en_US.UTF-8").lines().count(), 1);
        assert!(hosts("pinkstar").contains("127.0.1.1\tpinkstar\n"));
        assert!(zfs_options(16 << 30).contains(&format!("={}\n", 4u64 << 30)));
        assert!(zfs_options(0).contains(&format!("={}\n", 256u64 << 20)));
        assert!(sshd(false).contains("PasswordAuthentication no"));
        let t = fstab(&[FsEntry::new("UUID=1", "/", "ext4", "defaults", 1)]);
        assert!(t.ends_with("UUID=1 / ext4 defaults 0 1\n"));
    }
}

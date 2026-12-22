// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! What the partitions will look like. Pure arithmetic: the same plan and
//! disks always give the same layout, and the service writes exactly the
//! layout the summary showed.

use orbit_i18n::tr;
use serde::{Deserialize, Serialize};

use crate::disks::{Disk, GIB, MIB, TYPE_BIOS, TYPE_ESP};
use crate::plan::{Filesystem, Plan, Raid, Target};

const TYPE_LINUX: &str = "0fc63daf-8483-4772-8e79-3d69d8477de4";
const TYPE_ROOT: &str = "4f68bce3-e8cd-4db1-96e7-fbcaf984b709";
const TYPE_LUKS: &str = "ca7d7ccb-63ed-4c53-861c-1742536059cc";
const TYPE_ZFS: &str = "6a898cc3-1dd2-11b2-99a6-080020736631";

pub const BIOS_SIZE: u64 = MIB;
pub const ESP_SIZE: u64 = 512 * MIB;
pub const BOOT_SIZE: u64 = GIB;
pub const BPOOL_SIZE: u64 = 2 * GIB;
/// Left free at the end of a ZFS disk, so a replacement that is a few
/// sectors smaller still fits into the mirror.
const ZFS_TAIL: u64 = 16 * MIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// Where GRUB keeps its core image when the firmware is a BIOS.
    BiosBoot,
    Esp,
    /// ext4 for `/boot`, when the root file system is encrypted.
    Boot,
    /// The ZFS pool GRUB can read, for `/boot`.
    BootPool,
    /// `/`, or the LUKS container around it.
    Root,
    /// The ZFS pool for everything else.
    RootPool,
}

impl Role {
    pub fn title(self) -> &'static str {
        match self {
            Role::BiosBoot => tr("BIOS-Start"),
            Role::Esp => tr("EFI-Systempartition"),
            Role::Boot => tr("Startdateien"),
            Role::BootPool => tr("ZFS-Startpool"),
            Role::Root => tr("System"),
            Role::RootPool => tr("ZFS-Pool"),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Role::BiosBoot => "pinkstar-bios",
            Role::Esp => "pinkstar-esp",
            Role::Boot => "pinkstar-boot",
            Role::BootPool => "pinkstar-bpool",
            Role::Root => "pinkstar-root",
            Role::RootPool => "pinkstar-rpool",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPartition {
    pub role: Role,
    pub number: u32,
    pub start: u64,
    pub size: u64,
    pub parttype: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskLayout {
    pub disk: String,
    /// Write a new, empty table first.
    pub wipe: bool,
    pub table: String,
    pub partitions: Vec<NewPartition>,
    /// An EFI system partition that is already there and is only used.
    pub reuse_esp: Option<String>,
}

impl DiskLayout {
    pub fn find(&self, role: Role) -> Option<&NewPartition> {
        self.partitions.iter().find(|p| p.role == role)
    }

    /// Input for `sfdisk`, sizes in sectors.
    pub fn script(&self, sector: u64) -> String {
        let mut s = String::new();
        if self.wipe {
            s.push_str(&format!("label: {}\n", self.table));
        }
        s.push_str("unit: sectors\n");
        for p in &self.partitions {
            s.push_str(&format!(
                "{} : start={}, size={}, type={}",
                partition_path(&self.disk, p.number),
                p.start / sector,
                p.size / sector,
                p.parttype
            ));
            if self.table == "gpt" {
                s.push_str(&format!(", name=\"{}\"", p.role.label()));
            }
            s.push('\n');
        }
        s
    }
}

/// `/dev/sda` + 2 is `/dev/sda2`, `/dev/nvme0n1` + 2 is `/dev/nvme0n1p2`.
pub fn partition_path(disk: &str, number: u32) -> String {
    if disk.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disk}p{number}")
    } else {
        format!("{disk}{number}")
    }
}

/// Space the system partition needs at least.
pub fn min_root(plan: &Plan) -> u64 {
    match plan.profile {
        crate::plan::Profile::Desktop => 14 * GIB,
        crate::plan::Profile::Server => 5 * GIB,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    NoDisk,
    DiskMissing(String),
    TooSmall {
        need: u64,
        have: u64,
    },
    NoGap,
    /// Four primary partitions, or a logical one in the way.
    TableFull,
    /// GPT on a BIOS machine without a place for GRUB.
    Unsupported,
}

struct Builder {
    at: u64,
    number: u32,
    parts: Vec<NewPartition>,
}

impl Builder {
    fn add(&mut self, role: Role, size: u64, parttype: &str) {
        self.parts.push(NewPartition {
            role,
            number: self.number,
            start: self.at,
            size,
            parttype: parttype.to_owned(),
        });
        self.at += size;
        self.number += 1;
    }
}

fn root_parts(b: &mut Builder, plan: &Plan, end: u64, gpt: bool) -> Result<(), LayoutError> {
    let t = |gpt_type: &'static str| if gpt { gpt_type } else { "83" };
    let need = min_root(plan);
    if plan.storage.encrypt {
        b.add(Role::Boot, BOOT_SIZE, t(TYPE_LINUX));
    }
    let have = end.saturating_sub(b.at) / MIB * MIB;
    if have < need {
        let extra = if plan.storage.encrypt { BOOT_SIZE } else { 0 };
        return Err(LayoutError::TooSmall {
            need: need + extra,
            have: have + extra,
        });
    }
    let ty = if plan.storage.encrypt {
        TYPE_LUKS
    } else {
        TYPE_ROOT
    };
    b.add(Role::Root, have, t(ty));
    Ok(())
}

/// The new partitions for `plan`. Empty for manual partitioning, where
/// nothing is created. `uefi` is how the machine runs right now.
pub fn compute(plan: &Plan, disks: &[Disk], uefi: bool) -> Result<Vec<DiskLayout>, LayoutError> {
    let find = |r: &crate::plan::DiskRef| {
        disks
            .iter()
            .find(|d| d.matches(r))
            .ok_or_else(|| LayoutError::DiskMissing(r.path.clone()))
    };
    match &plan.storage.target {
        Target::WholeDisks { disks: refs } => {
            let chosen = refs.iter().map(find).collect::<Result<Vec<_>, _>>()?;
            // Same table on every disk of the pool, cut to the smallest.
            let smallest = chosen
                .iter()
                .map(|d| d.size)
                .min()
                .ok_or(LayoutError::NoDisk)?;
            let end = smallest.saturating_sub(MIB) / MIB * MIB;
            let zfs = plan.is_zfs();
            // Both ways to start are prepared, so the disk also boots after
            // a move to the other kind of firmware is repaired.
            let mut b = Builder {
                at: MIB,
                number: 1,
                parts: Vec::new(),
            };
            b.add(Role::BiosBoot, BIOS_SIZE, TYPE_BIOS);
            b.add(Role::Esp, ESP_SIZE, TYPE_ESP);
            if zfs {
                b.add(Role::BootPool, BPOOL_SIZE, TYPE_ZFS);
                let have = end.saturating_sub(ZFS_TAIL + b.at) / MIB * MIB;
                let need = match plan.storage.raid {
                    Raid::Single | Raid::Mirror => min_root(plan),
                    // Several disks carry the data together.
                    _ => min_root(plan) / 2,
                };
                if have < need {
                    return Err(LayoutError::TooSmall { need, have });
                }
                b.add(Role::RootPool, have, TYPE_ZFS);
            } else {
                root_parts(&mut b, plan, end, true)?;
            }
            Ok(chosen
                .iter()
                .map(|d| DiskLayout {
                    disk: d.path.clone(),
                    wipe: true,
                    table: "gpt".into(),
                    partitions: b.parts.clone(),
                    reuse_esp: None,
                })
                .collect())
        }
        Target::FreeSpace { disk } => {
            let d = find(disk)?;
            let (start, size) = d.largest_gap().ok_or(LayoutError::NoGap)?;
            let gpt = d.table == "gpt";
            if !gpt && uefi {
                return Err(LayoutError::Unsupported);
            }
            let number = (1..=128)
                .find(|n| d.partitions.iter().all(|p| p.number != *n))
                .unwrap_or(1);
            let taken = |n: u32| d.partitions.iter().any(|p| p.number == n);
            let mut b = Builder {
                at: start,
                number,
                parts: Vec::new(),
            };
            let esp = d
                .partitions
                .iter()
                .find(|p| p.is_esp() && p.fstype == "vfat");
            let mut reuse_esp = None;
            if uefi {
                match esp {
                    Some(p) => reuse_esp = Some(p.path.clone()),
                    None => b.add(Role::Esp, ESP_SIZE, TYPE_ESP),
                }
            } else if gpt
                && !d
                    .partitions
                    .iter()
                    .any(|p| p.parttype.eq_ignore_ascii_case(TYPE_BIOS))
            {
                b.add(Role::BiosBoot, BIOS_SIZE, TYPE_BIOS);
            }
            root_parts(&mut b, plan, start + size, gpt)?;
            // Numbers may have holes; renumber around the existing ones.
            let mut n = 0;
            for p in &mut b.parts {
                n += 1;
                while taken(n) {
                    n += 1;
                }
                p.number = n;
            }
            if !gpt && (n > 4 || d.partitions.iter().any(|p| p.number > 4)) {
                return Err(LayoutError::TableFull);
            }
            Ok(vec![DiskLayout {
                disk: d.path.clone(),
                wipe: false,
                table: d.table.clone(),
                partitions: b.parts,
                reuse_esp,
            }])
        }
        Target::Manual { .. } => Ok(Vec::new()),
    }
}

/// The groups of disks `zpool create` gets for `raid`, by index.
pub fn vdevs(raid: Raid, n: usize) -> Vec<(&'static str, Vec<usize>)> {
    let all: Vec<usize> = (0..n).collect();
    match raid {
        Raid::Single => vec![("", all)],
        Raid::Mirror => vec![("mirror", all)],
        Raid::Raid10 => all.chunks(2).map(|c| ("mirror", c.to_vec())).collect(),
        Raid::Raidz1 => vec![("raidz1", all)],
        Raid::Raidz2 => vec![("raidz2", all)],
    }
}

pub fn filesystem_note(fs: Filesystem) -> &'static str {
    match fs {
        Filesystem::Ext4 => tr("Bewährt und schnell. Passt für fast alle Rechner."),
        Filesystem::Btrfs => tr("Mit Unterbereichen für System und Daten und mit Prüfsummen."),
        Filesystem::Zfs => {
            tr("Prüfsummen, Kompression und Snapshots. Auf mehreren Platten gespiegelt.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disks::Partition;
    use crate::plan::{sample, DiskRef};

    fn disk(path: &str, size: u64) -> Disk {
        Disk {
            path: path.into(),
            size,
            sector: 512,
            ..Disk::default()
        }
    }

    fn whole(paths: &[&str]) -> Target {
        Target::WholeDisks {
            disks: paths
                .iter()
                .map(|p| DiskRef {
                    path: (*p).into(),
                    serial: String::new(),
                    size: 0,
                })
                .collect(),
        }
    }

    fn sane(l: &DiskLayout, size: u64) {
        let mut at = MIB;
        for p in &l.partitions {
            assert_eq!(p.start % MIB, 0);
            assert!(p.start >= at && p.size > 0);
            at = p.start + p.size;
        }
        assert!(at <= size - MIB);
    }

    #[test]
    fn a_whole_disk() {
        let mut p = sample();
        p.storage.target = whole(&["/dev/nvme0n1"]);
        let l = compute(&p, &[disk("/dev/nvme0n1", 64 * GIB)], true).unwrap_or_default();
        sane(&l[0], 64 * GIB);
        let roles: Vec<Role> = l[0].partitions.iter().map(|p| p.role).collect();
        assert_eq!(roles, [Role::BiosBoot, Role::Esp, Role::Root]);
        p.storage.encrypt = true;
        let l = compute(&p, &[disk("/dev/nvme0n1", 64 * GIB)], true).unwrap_or_default();
        assert!(l[0].find(Role::Boot).is_some());
        assert_eq!(partition_path("/dev/nvme0n1", 3), "/dev/nvme0n1p3");
        assert_eq!(partition_path("/dev/sda", 3), "/dev/sda3");
    }

    #[test]
    fn a_mirror_is_cut_to_the_smaller_disk() {
        let mut p = sample();
        p.storage.filesystem = Filesystem::Zfs;
        p.storage.raid = Raid::Mirror;
        p.storage.target = whole(&["/dev/sda", "/dev/sdb"]);
        let d = [disk("/dev/sda", 80 * GIB), disk("/dev/sdb", 64 * GIB)];
        let l = compute(&p, &d, false).unwrap_or_default();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].partitions, l[1].partitions);
        sane(&l[0], 64 * GIB);
        assert!(l[0].script(512).starts_with("label: gpt\n"));
        assert_eq!(vdevs(Raid::Mirror, 2), [("mirror", vec![0, 1])]);
        assert_eq!(
            vdevs(Raid::Raid10, 4),
            [("mirror", vec![0, 1]), ("mirror", vec![2, 3])]
        );
    }

    #[test]
    fn free_space_keeps_what_is_there() {
        let mut p = sample();
        p.storage.target = Target::FreeSpace {
            disk: DiskRef {
                path: "/dev/sda".into(),
                serial: String::new(),
                size: 0,
            },
        };
        let mut d = disk("/dev/sda", 100 * GIB);
        d.table = "gpt".into();
        d.partitions = vec![
            Partition {
                path: "/dev/sda1".into(),
                number: 1,
                start: MIB,
                size: 100 * MIB,
                fstype: "vfat".into(),
                parttype: TYPE_ESP.into(),
                ..Partition::default()
            },
            Partition {
                path: "/dev/sda3".into(),
                number: 3,
                start: 101 * MIB,
                size: 40 * GIB,
                fstype: "ntfs".into(),
                ..Partition::default()
            },
        ];
        let l = compute(&p, &[d.clone()], true).unwrap_or_default();
        assert!(!l[0].wipe);
        assert_eq!(l[0].reuse_esp.as_deref(), Some("/dev/sda1"));
        assert_eq!(l[0].partitions[0].number, 2);
        assert!(l[0].partitions[0].start >= 101 * MIB + 40 * GIB);
        assert!(!l[0].script(512).contains("label"));
        // Without UEFI, GRUB needs its own small partition.
        let l = compute(&p, &[d.clone()], false).unwrap_or_default();
        assert_eq!(
            l[0].partitions
                .iter()
                .map(|p| (p.role, p.number))
                .collect::<Vec<_>>(),
            [(Role::BiosBoot, 2), (Role::Root, 4)]
        );
        d.table = String::new();
        assert_eq!(compute(&p, &[d], true), Err(LayoutError::NoGap));
    }

    #[test]
    fn too_small_and_missing_disks() {
        let mut p = sample();
        p.storage.target = whole(&["/dev/sda"]);
        assert!(matches!(
            compute(&p, &[disk("/dev/sda", 8 * GIB)], true),
            Err(LayoutError::TooSmall { .. })
        ));
        assert!(matches!(
            compute(&p, &[], true),
            Err(LayoutError::DiskMissing(_))
        ));
    }
}

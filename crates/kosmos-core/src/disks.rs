// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The disks of the machine, read with `lsblk`. Reading never opens a disk
//! for writing.

use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use orbit_i18n::tr;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::plan::{digest, DiskRef};

pub const MIB: u64 = 1 << 20;
pub const GIB: u64 = 1 << 30;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Disk {
    pub path: String,
    pub model: String,
    pub serial: String,
    pub size: u64,
    /// `nvme`, `sata`, `usb`, `virtio`, `mmc` or empty.
    pub transport: String,
    pub rotational: bool,
    pub removable: bool,
    pub read_only: bool,
    pub sector: u64,
    /// `gpt`, `dos` or empty.
    pub table: String,
    /// The installer runs from this disk.
    pub medium: bool,
    /// Something on it is mounted or in use.
    pub busy: bool,
    pub partitions: Vec<Partition>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Partition {
    pub path: String,
    pub number: u32,
    /// In bytes from the start of the disk.
    pub start: u64,
    pub size: u64,
    pub fstype: String,
    pub label: String,
    pub partuuid: String,
    pub parttype: String,
    pub mounted: bool,
}

pub const TYPE_ESP: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
pub const TYPE_BIOS: &str = "21686148-6449-6e6f-744e-656564454649";

impl Partition {
    pub fn is_esp(&self) -> bool {
        self.parttype.eq_ignore_ascii_case(TYPE_ESP) || self.parttype.eq_ignore_ascii_case("0xef")
    }

    /// What is on it, as far as the signature tells.
    pub fn content(&self) -> String {
        let fs = match self.fstype.as_str() {
            "" => tr("leer oder unbekannt"),
            "BitLocker" => tr("Windows, mit BitLocker verschlüsselt"),
            "crypto_LUKS" => tr("verschlüsselt (LUKS)"),
            "ntfs" => tr("Windows (NTFS)"),
            "zfs_member" => tr("Teil eines ZFS-Pools"),
            "linux_raid_member" => tr("Teil eines RAID"),
            "LVM2_member" => tr("Teil von LVM"),
            "vfat" if self.is_esp() => tr("EFI-Systempartition"),
            other => other,
        };
        if self.label.is_empty() {
            fs.to_owned()
        } else {
            format!("{fs} „{}“", self.label)
        }
    }
}

impl Disk {
    pub fn reference(&self) -> DiskRef {
        DiskRef {
            path: self.path.clone(),
            serial: self.serial.clone(),
            size: self.size,
        }
    }

    pub fn matches(&self, r: &DiskRef) -> bool {
        self.path == r.path
            && (r.size == 0 || self.size == r.size)
            && (r.serial.is_empty() || self.serial == r.serial)
    }

    pub fn kind(&self) -> &'static str {
        match self.transport.as_str() {
            "nvme" => "NVMe-SSD",
            "usb" => "USB",
            "mmc" => tr("Speicherkarte"),
            "virtio" => tr("Virtuelle Platte"),
            _ if self.rotational => tr("Festplatte"),
            _ => "SSD",
        }
    }

    /// `Samsung SSD 990 PRO`, or the kind if the disk has no name.
    pub fn name(&self) -> String {
        if self.model.is_empty() {
            self.kind().to_owned()
        } else {
            self.model.clone()
        }
    }

    /// Why this disk cannot be a target, if so.
    pub fn blocked(&self) -> Option<&'static str> {
        if self.medium {
            Some(tr("Von diesem Laufwerk läuft der Installer"))
        } else if self.read_only {
            Some(tr("Schreibgeschützt"))
        } else if self.busy {
            Some(tr("Wird gerade benutzt"))
        } else {
            None
        }
    }

    /// Start and size in bytes of the largest gap, aligned to 1 MiB.
    pub fn largest_gap(&self) -> Option<(u64, u64)> {
        if self.table.is_empty() {
            return None;
        }
        // The primary table takes the first MiB, the backup table of GPT
        // the last one.
        let end = self.size.saturating_sub(MIB) / MIB * MIB;
        let mut used: Vec<(u64, u64)> = self
            .partitions
            .iter()
            .map(|p| (p.start, p.start + p.size))
            .collect();
        used.sort_unstable();
        used.push((end, end));
        let mut at = MIB;
        let mut best: Option<(u64, u64)> = None;
        for (start, stop) in used {
            let from = at.div_ceil(MIB) * MIB;
            let to = start / MIB * MIB;
            if to > from && best.is_none_or(|(_, size)| to - from > size) {
                best = Some((from, to - from));
            }
            at = at.max(stop);
        }
        best
    }
}

/// Changes whenever anything about the disks changes.
pub fn generation(disks: &[Disk]) -> String {
    digest(serde_json::to_string(disks).unwrap_or_default().as_bytes())
}

const COLUMNS: &str =
    "PATH,KNAME,TYPE,SIZE,MODEL,SERIAL,TRAN,ROTA,RM,RO,LOG-SEC,PTTYPE,PARTN,START,\
FSTYPE,LABEL,PARTUUID,PARTTYPE,MOUNTPOINTS,PKNAME";

pub fn read() -> io::Result<Vec<Disk>> {
    let out = Command::new("lsblk")
        // Without the tree partitions stand next to their disk, not in it.
        .args(["--json", "--bytes", "--tree", "--output", COLUMNS])
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other("lsblk failed"));
    }
    let medium = medium_devices(
        &fs::read_to_string("/proc/self/mountinfo").unwrap_or_default(),
        Path::new("/sys"),
    );
    parse(&out.stdout, &medium)
}

/// The kernel names of everything the live medium rests on: the device it
/// is mounted from and, where that is a mapped device, what lies below it.
///
/// Started through Ventoy, the medium is `/dev/mapper/ventoy`, a mapped
/// device on the stick that has no entry in `/dev` and that `lsblk` does
/// not show. Only the device numbers of the kernel lead from the mount to
/// the stick, so that it is not offered as a place to install to.
fn medium_devices(mountinfo: &str, sys: &Path) -> Vec<String> {
    let Some(id) = mountinfo.lines().find_map(|l| {
        let f: Vec<&str> = l.split(' ').collect();
        (f.len() > 4 && ["/run/live/medium", "/run/initramfs/live"].contains(&f[4]))
            .then(|| f[2].to_owned())
    }) else {
        return Vec::new();
    };
    let Some(name) = fs::read_link(sys.join("dev/block").join(&id))
        .ok()
        .and_then(|l| Some(l.file_name()?.to_string_lossy().into_owned()))
    else {
        return Vec::new();
    };
    let mut names = vec![name];
    let mut at = 0;
    // A mapped device may rest on another one; none rests on itself.
    while at < names.len() && names.len() < 16 {
        let below = sys.join("class/block").join(&names[at]).join("slaves");
        if let Ok(entries) = fs::read_dir(below) {
            for e in entries.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        at += 1;
    }
    names
}

fn text(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn number(v: &Value, key: &str) -> u64 {
    match &v[key] {
        Value::Number(n) => n.as_u64().unwrap_or(0),
        Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn flag(v: &Value, key: &str) -> bool {
    match &v[key] {
        Value::Bool(b) => *b,
        Value::String(s) => s == "1",
        Value::Number(n) => n.as_u64() == Some(1),
        _ => false,
    }
}

fn mounted(v: &Value) -> bool {
    v["mountpoints"]
        .as_array()
        .is_some_and(|m| m.iter().any(|p| p.as_str().is_some_and(|s| !s.is_empty())))
}

fn in_use(v: &Value) -> bool {
    mounted(v)
        || v["children"].as_array().is_some_and(|c| {
            c.iter()
                .any(|c| in_use(c) || !["part"].contains(&text(c, "type").as_str()))
        })
}

fn has(v: &Value, kname: &str) -> bool {
    text(v, "kname") == kname
        || v["children"]
            .as_array()
            .is_some_and(|c| c.iter().any(|c| has(c, kname)))
}

fn parse(json: &[u8], medium: &[String]) -> io::Result<Vec<Disk>> {
    let root: Value = serde_json::from_slice(json).map_err(io::Error::other)?;
    let none = Vec::new();
    let mut disks = Vec::new();
    for d in root["blockdevices"].as_array().unwrap_or(&none) {
        let path = text(d, "path");
        let size = number(d, "size");
        // zram, RAM disks, floppies and empty card readers are no targets.
        let skip = [
            "/dev/zram",
            "/dev/ram",
            "/dev/fd",
            "/dev/loop",
            "/dev/nbd",
            "/dev/zd",
        ];
        if text(d, "type") != "disk" || size == 0 || skip.iter().any(|s| path.starts_with(s)) {
            continue;
        }
        let sector = number(d, "log-sec").max(512);
        let mut transport = text(d, "tran");
        if transport.is_empty() {
            for (prefix, t) in [
                ("/dev/vd", "virtio"),
                ("/dev/nvme", "nvme"),
                ("/dev/mmcblk", "mmc"),
            ] {
                if path.starts_with(prefix) {
                    transport = t.to_owned();
                }
            }
        }
        let partitions = d["children"]
            .as_array()
            .unwrap_or(&none)
            .iter()
            .filter(|c| text(c, "type") == "part")
            .map(|c| Partition {
                path: text(c, "path"),
                number: number(c, "partn") as u32,
                // The kernel counts partition starts in 512 byte units.
                start: number(c, "start") * 512,
                size: number(c, "size"),
                fstype: text(c, "fstype"),
                label: text(c, "label"),
                partuuid: text(c, "partuuid"),
                parttype: text(c, "parttype"),
                mounted: in_use(c),
            })
            .collect();
        disks.push(Disk {
            model: text(d, "model"),
            serial: text(d, "serial"),
            size,
            transport,
            rotational: flag(d, "rota"),
            removable: flag(d, "rm"),
            read_only: flag(d, "ro"),
            sector,
            table: text(d, "pttype"),
            medium: medium.iter().any(|m| has(d, m)),
            busy: in_use(d),
            partitions,
            path,
        });
    }
    disks.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(disks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const LSBLK: &str = r#"{"blockdevices":[
     {"path":"/dev/sda","kname":"sda","type":"disk","size":256060514304,"model":"Samsung SSD 860 ","serial":"S3Z","tran":"sata","rota":false,"rm":false,"ro":false,"log-sec":512,"pttype":"gpt","mountpoints":[null],
      "children":[
       {"path":"/dev/sda1","kname":"sda1","type":"part","size":104857600,"partn":1,"start":2048,"fstype":"vfat","label":null,"partuuid":"aa","parttype":"c12a7328-f81f-11d2-ba4b-00a0c93ec93b","mountpoints":[null]},
       {"path":"/dev/sda2","kname":"sda2","type":"part","size":100000595968,"partn":2,"start":206848,"fstype":"BitLocker","label":null,"partuuid":"bb","mountpoints":[null]}]},
     {"path":"/dev/sdb","kname":"sdb","type":"disk","size":16000000000,"model":"Stick","serial":"U1","tran":"usb","rota":true,"rm":true,"ro":false,"log-sec":512,"pttype":"gpt","mountpoints":[null],
      "children":[{"path":"/dev/sdb1","kname":"sdb1","type":"part","size":2000000000,"partn":1,"start":64,"fstype":"iso9660","mountpoints":["/run/live/medium"]}]},
     {"path":"/dev/vda","kname":"vda","type":"disk","size":20000000000,"model":null,"serial":null,"tran":null,"rota":true,"rm":false,"ro":false,"log-sec":512,"pttype":null,"mountpoints":[null]},
     {"path":"/dev/loop0","kname":"loop0","type":"loop","size":5,"mountpoints":["/x"]},
     {"path":"/dev/sr0","kname":"sr0","type":"rom","size":5,"mountpoints":[null]}]}"#;

    fn disks() -> Vec<Disk> {
        parse(LSBLK.as_bytes(), &["sdb1".to_owned()]).unwrap_or_default()
    }

    /// Started through Ventoy, `lsblk` shows the stick as if nothing used
    /// it; the way from the mount to the stick goes through `/sys`.
    #[test]
    fn a_medium_on_a_mapped_device_marks_its_stick() {
        let lsblk = r#"{"blockdevices":[
         {"path":"/dev/sda","kname":"sda","type":"disk","size":64000000000,"model":"Stick","serial":"V1","tran":"usb","rota":true,"rm":true,"ro":false,"log-sec":512,"pttype":"gpt","mountpoints":[null],
          "children":[
           {"path":"/dev/sda1","kname":"sda1","type":"part","size":63900000000,"partn":1,"start":2048,"fstype":"exfat","label":"Ventoy","mountpoints":[null]},
           {"path":"/dev/sda2","kname":"sda2","type":"part","size":33554432,"partn":2,"start":124800000,"fstype":"vfat","label":"VTOYEFI","mountpoints":[null]}]},
         {"path":"/dev/nvme0n1","kname":"nvme0n1","type":"disk","size":512000000000,"model":"SSD","serial":"N1","tran":"nvme","rota":false,"rm":false,"ro":false,"log-sec":512,"pttype":null,"mountpoints":[null]}]}"#;
        // The mapped device 253:0 is dm-0 and rests on the first partition.
        let sys = std::env::temp_dir().join(format!("kosmos-sys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&sys);
        let made = fs::create_dir_all(sys.join("dev/block"))
            .and_then(|()| fs::create_dir_all(sys.join("class/block/dm-0/slaves/sda1")))
            .and_then(|()| {
                std::os::unix::fs::symlink(
                    "../../devices/virtual/block/dm-0",
                    sys.join("dev/block/253:0"),
                )
            });
        assert!(made.is_ok(), "{made:?}");
        let mounts = "23 1 0:21 / /run rw - tmpfs tmpfs rw\n\
            40 23 253:0 / /run/live/medium ro,noatime - iso9660 /dev/mapper/ventoy ro\n";
        let medium = medium_devices(mounts, &sys);
        let _ = fs::remove_dir_all(&sys);
        assert_eq!(medium, ["dm-0", "sda1"]);

        let d = parse(lsblk.as_bytes(), &medium).unwrap_or_default();
        assert_eq!(d.len(), 2);
        let stick = d.iter().find(|d| d.path == "/dev/sda");
        let disk = d.iter().find(|d| d.path == "/dev/nvme0n1");
        assert!(stick.is_some_and(|d| d.medium && d.blocked().is_some()));
        assert!(disk.is_some_and(|d| !d.medium && d.blocked().is_none()));
        // Without the medium mounted nothing is marked.
        assert!(medium_devices("23 1 0:21 / /run rw - tmpfs tmpfs rw\n", &sys).is_empty());
    }

    #[test]
    fn finds_disks_and_the_medium() {
        let d = disks();
        assert_eq!(
            d.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(),
            ["/dev/sda", "/dev/sdb", "/dev/vda"]
        );
        assert!(d[0].blocked().is_none() && d[0].partitions[0].is_esp());
        assert!(d[1].medium && d[1].blocked().is_some());
        assert_eq!(
            (d[2].transport.as_str(), d[2].table.as_str()),
            ("virtio", "")
        );
    }

    #[test]
    fn finds_the_gap_behind_windows() {
        let d = &disks()[0];
        let (start, size) = d.largest_gap().unwrap_or_default();
        assert_eq!(start % MIB, 0);
        assert!(start >= d.partitions[1].start + d.partitions[1].size);
        assert!(start + size <= d.size - MIB);
        assert!(size > 150 * GIB / 2);
        assert_eq!(disks()[2].largest_gap(), None);
    }

    #[test]
    fn a_swapped_disk_does_not_match() {
        let d = &disks()[0];
        let mut r = d.reference();
        assert!(d.matches(&r));
        r.serial = "other".into();
        assert!(!d.matches(&r));
        r = d.reference();
        r.size += 1;
        assert!(!d.matches(&r));
    }

    #[test]
    fn the_generation_follows_the_partitions() {
        let a = disks();
        let mut b = a.clone();
        assert_eq!(generation(&a), generation(&b));
        b[0].partitions.pop();
        assert_ne!(generation(&a), generation(&b));
    }

    /// What `lsblk` prints here has the shape the reader expects.
    #[test]
    fn real_disks_have_their_partitions() {
        let known = |p: &str| {
            Path::new("/sys/class/block")
                .join(p.trim_start_matches("/dev/"))
                .join("partition")
                .exists()
        };
        // A container without disks has nothing to compare.
        let Ok(disks) = read() else { return };
        for d in disks {
            let name = d.path.trim_start_matches("/dev/");
            let there = fs::read_dir(Path::new("/sys/class/block").join(name))
                .map(|r| {
                    r.flatten()
                        .filter(|e| e.path().join("partition").exists())
                        .count()
                })
                .unwrap_or(0);
            assert_eq!(d.partitions.len(), there, "{}", d.path);
            assert!(d.partitions.iter().all(|p| known(&p.path) && p.size > 0));
        }
    }
}

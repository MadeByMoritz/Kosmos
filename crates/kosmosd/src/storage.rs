// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Partitions, file systems and pools: from the plan to a mounted, empty
//! system.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use kosmos_core::disks::Disk;
use kosmos_core::layout::{self, partition_path, vdevs, DiskLayout, Role};
use kosmos_core::plan::{Filesystem, MountPoint, Plan, Raid, Swap, Target};

use crate::files::{FsEntry, Pools, LUKS_NAME, ROOT_DATASET};
use crate::run::{fault, At, Result, Run};
use crate::state::Shared;

pub const TARGET: &str = "/run/kosmos/target";

/// An EFI system partition the new system starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Esp {
    pub partition: String,
    pub uuid: String,
    /// Made for this system alone, so the fallback loader may go there.
    pub own: bool,
}

/// What the later steps need to know about the disks.
#[derive(Debug, Default)]
pub struct Mounted {
    pub fstab: Vec<FsEntry>,
    pub crypttab: Option<String>,
    pub esps: Vec<Esp>,
    /// Disks GRUB goes onto when the machine starts with a BIOS.
    pub bios_disks: Vec<String>,
    pub pools: Option<Pools>,
}

pub struct Storage<'a> {
    pub log: &'a Shared,
    pub plan: &'a Plan,
    pub passphrase: &'a str,
    pub disks: &'a [Disk],
    pub uefi: bool,
    pub layouts: Vec<DiskLayout>,
}

/// Names of the pools. A pool of another PinkStarOS on a disk that is not
/// touched would make the name ambiguous at the next start.
pub fn pool_names(taken: &[String]) -> Pools {
    let free = |p: &Pools| !taken.iter().any(|t| *t == p.root || *t == p.boot);
    let first = Pools {
        root: "pinkstar".into(),
        boot: "pinkboot".into(),
    };
    if free(&first) {
        return first;
    }
    (2..)
        .map(|n| Pools {
            root: format!("pinkstar{n}"),
            boot: format!("pinkboot{n}"),
        })
        .find(free)
        .unwrap_or(first)
}

/// Names out of `zpool import`, which lists pools that could be imported.
fn importable(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.trim_start().strip_prefix("pool: "))
        .map(|n| n.trim().to_owned())
        .collect()
}

/// `zpool create` for the root pool, without the password.
fn root_pool(pools: &Pools, encrypt: bool, raid: Raid, devices: &[String]) -> Vec<String> {
    let mut a: Vec<String> = ["create", "-f", "-o", "ashift=12", "-o", "autotrim=on"]
        .map(Into::into)
        .into();
    let mut opts = vec![
        "acltype=posixacl",
        "xattr=sa",
        "dnodesize=auto",
        "compression=lz4",
        "normalization=formD",
        "relatime=on",
        "canmount=off",
        "mountpoint=/",
    ];
    if encrypt {
        opts.extend([
            "encryption=aes-256-gcm",
            "keyformat=passphrase",
            "keylocation=prompt",
        ]);
    }
    for o in opts {
        a.extend(["-O".into(), o.into()]);
    }
    a.extend(["-R".into(), TARGET.into(), pools.root.clone()]);
    add_vdevs(&mut a, raid, devices);
    a
}

/// The boot pool only has features GRUB can read. It is a mirror over all
/// disks whatever the level of the root pool, so any one disk can start.
fn boot_pool(pools: &Pools, devices: &[String]) -> Vec<String> {
    let mut a: Vec<String> = [
        "create",
        "-f",
        "-o",
        "ashift=12",
        "-o",
        "autotrim=on",
        "-o",
        "compatibility=grub2",
    ]
    .map(Into::into)
    .into();
    for o in [
        "devices=off",
        "acltype=posixacl",
        "xattr=sa",
        "compression=lz4",
        "normalization=formD",
        "relatime=on",
        "canmount=off",
        "mountpoint=none",
    ] {
        a.extend(["-O".into(), o.into()]);
    }
    a.extend(["-R".into(), TARGET.into(), pools.boot.clone()]);
    let raid = if devices.len() > 1 {
        Raid::Mirror
    } else {
        Raid::Single
    };
    add_vdevs(&mut a, raid, devices);
    a
}

fn add_vdevs(a: &mut Vec<String>, raid: Raid, devices: &[String]) {
    for (kind, members) in vdevs(raid, devices.len()) {
        if !kind.is_empty() {
            a.push(kind.into());
        }
        a.extend(members.into_iter().filter_map(|i| devices.get(i).cloned()));
    }
}

impl Storage<'_> {
    fn run(&self, code: &str, program: &str) -> Run<'_> {
        Run::new(self.log, code, program)
    }

    fn zfs(&self) -> bool {
        self.plan.is_zfs()
    }

    pub fn partition(&self) -> Result<()> {
        for l in &self.layouts {
            let disk = self
                .disks
                .iter()
                .find(|d| d.path == l.disk)
                .ok_or_else(|| fault("partition.disk", &l.disk))?;
            // The old table, readable for `sfdisk`, in case someone needs it.
            let _ = self
                .run("partition.dump", "sfdisk")
                .args(["--dump", &l.disk])
                .go();
            if l.wipe {
                self.clear(disk)?;
            }
            let mut r = self.run("partition.sfdisk", "sfdisk").args([
                "--wipe",
                "always",
                "--wipe-partitions",
                "always",
            ]);
            if !l.wipe {
                r = r.arg("--append");
            }
            r.arg(&l.disk).input(l.script(disk.sector.max(512))).go()?;
            self.settle()?;
            self.confirm(l)?;
        }
        Ok(())
    }

    /// Removes the signatures inside the old partitions too. Otherwise an
    /// old pool or array comes back to life where a new partition starts at
    /// the same place.
    fn clear(&self, d: &Disk) -> Result<()> {
        for p in &d.partitions {
            if p.fstype == "zfs_member" {
                let _ = self
                    .run("partition.labelclear", "zpool")
                    .args(["labelclear", "-f", &p.path])
                    .go();
            }
            self.run("partition.wipe", "wipefs")
                .args(["--all", "--force", &p.path])
                .go()?;
        }
        self.run("partition.wipe", "wipefs")
            .args(["--all", "--force", &d.path])
            .go()
    }

    fn settle(&self) -> Result<()> {
        self.run("partition.settle", "udevadm")
            .args(["settle", "--timeout=30"])
            .go()
    }

    /// The kernel has to see exactly the planned partitions.
    fn confirm(&self, l: &DiskLayout) -> Result<()> {
        let read =
            |path: String| -> Option<u64> { fs::read_to_string(path).ok()?.trim().parse().ok() };
        for p in &l.partitions {
            let path = partition_path(&l.disk, p.number);
            let name = path.trim_start_matches("/dev/").to_owned();
            // sysfs counts in 512 bytes, whatever the sector size.
            let fits = || {
                read(format!("/sys/class/block/{name}/start")) == Some(p.start / 512)
                    && read(format!("/sys/class/block/{name}/size")) == Some(p.size / 512)
                    && Path::new(&path).exists()
            };
            if !(0..50).any(|_| {
                let ok = fits();
                if !ok {
                    thread::sleep(Duration::from_millis(100));
                }
                ok
            }) {
                return Err(fault("partition.confirm", path));
            }
        }
        Ok(())
    }

    fn blkid(&self, tag: &str, partition: &str) -> Result<String> {
        let out = self
            .run("format.blkid", "blkid")
            .args(["-c", "/dev/null", "-s", tag, "-o", "value", partition])
            .read()?;
        let v = out.trim().to_owned();
        if v.is_empty() {
            return Err(fault("format.blkid", format!("{partition}: {tag}")));
        }
        Ok(v)
    }

    fn uuid(&self, partition: &str) -> Result<String> {
        Ok(format!("UUID={}", self.blkid("UUID", partition)?))
    }

    fn mount(&self, source: &str, point: &str, options: &str) -> Result<()> {
        let at = inside(point);
        fs::create_dir_all(&at).at("format.mkdir", &at)?;
        self.run("format.mount", "mount")
            .args(["-o", options, source])
            .arg(at)
            .go()
    }

    fn mkfs(&self, fs_kind: Filesystem, partition: &str) -> Result<()> {
        match fs_kind {
            Filesystem::Btrfs => self
                .run("format.btrfs", "mkfs.btrfs")
                .args(["-q", "-f", "-L", "PinkStarOS", partition])
                .go(),
            _ => self
                .run("format.ext4", "mkfs.ext4")
                .args(["-q", "-F", "-L", "PinkStarOS", partition])
                .go(),
        }
    }

    fn mkfs_vfat(&self, partition: &str) -> Result<()> {
        self.run("format.vfat", "mkfs.vfat")
            .args(["-F", "32", "-n", "PINKSTAR", partition])
            .go()
    }

    /// Makes the file systems and mounts them under [`TARGET`].
    pub fn format(&self) -> Result<Mounted> {
        fs::create_dir_all(TARGET).at("format.mkdir", TARGET)?;
        let mut m = Mounted::default();
        if let Target::Manual { mounts } = &self.plan.storage.target {
            self.manual(mounts, &mut m)?;
        } else if self.zfs() {
            self.pools(&mut m)?;
        } else {
            self.plain(&mut m)?;
        }
        if let Some(swap) = crate::files::swap_entry(self.plan) {
            m.fstab.push(swap);
        }
        Ok(m)
    }

    fn part(&self, l: &DiskLayout, role: Role) -> Option<String> {
        l.find(role).map(|p| partition_path(&l.disk, p.number))
    }

    fn bios_disks(&self, m: &mut Mounted) {
        if !self.uefi {
            m.bios_disks = self.layouts.iter().map(|l| l.disk.clone()).collect();
        }
    }

    /// The first ESP is mounted, the others are kept in step by
    /// `pinkstaros-esp-sync`.
    fn esps(&self, m: &mut Mounted) -> Result<()> {
        for l in &self.layouts {
            let (partition, own) = match (&l.reuse_esp, self.part(l, Role::Esp)) {
                (Some(p), _) => (p.clone(), false),
                (None, Some(p)) => {
                    self.mkfs_vfat(&p)?;
                    (p, l.wipe)
                }
                _ => continue,
            };
            let uuid = self.blkid("UUID", &partition)?;
            m.esps.push(Esp {
                partition,
                uuid,
                own,
            });
        }
        if let Some(e) = m.esps.first() {
            self.mount(&e.partition, "/boot/efi", "umask=0077")?;
            // The system has to come up without the first disk of a mirror.
            m.fstab.push(FsEntry::new(
                format!("UUID={}", e.uuid),
                "/boot/efi",
                "vfat",
                "umask=0077,nofail,x-systemd.device-timeout=10s",
                1,
            ));
        }
        Ok(())
    }

    /// Creates and mounts `/`, for Btrfs with subvolumes for the system and
    /// for the data of the users.
    fn root(&self, device: &str, source: &str, home: bool, m: &mut Mounted) -> Result<()> {
        let fs_kind = self.plan.storage.filesystem;
        self.mkfs(fs_kind, device)?;
        let source = if source.is_empty() {
            self.uuid(device)?
        } else {
            source.to_owned()
        };
        if fs_kind != Filesystem::Btrfs {
            self.mount(device, "/", "noatime")?;
            m.fstab.push(FsEntry::new(
                source,
                "/",
                "ext4",
                "noatime,errors=remount-ro",
                1,
            ));
            return Ok(());
        }
        self.mount(device, "/", "noatime")?;
        let subvolumes: &[(&str, &str)] = if home {
            &[("@", "/"), ("@home", "/home")]
        } else {
            &[("@", "/")]
        };
        for (name, _) in subvolumes {
            self.run("format.subvolume", "btrfs")
                .args(["-q", "subvolume", "create"])
                .arg(inside(name))
                .go()?;
        }
        self.run("format.umount", "umount").arg(TARGET).go()?;
        for (name, point) in subvolumes {
            let options = format!("noatime,compress=zstd:1,subvol={name}");
            self.mount(device, point, &options)?;
            m.fstab
                .push(FsEntry::new(source.clone(), point, "btrfs", &options, 0));
        }
        Ok(())
    }

    fn plain(&self, m: &mut Mounted) -> Result<()> {
        let l = self
            .layouts
            .first()
            .ok_or_else(|| fault("format.layout", "empty"))?;
        let root = self
            .part(l, Role::Root)
            .ok_or_else(|| fault("format.layout", "root"))?;
        if self.plan.storage.encrypt {
            // Over standard input there is no line end in the key.
            self.run("format.luks", "cryptsetup")
                .args([
                    "luksFormat",
                    "--batch-mode",
                    "--type",
                    "luks2",
                    "--label",
                    "pinkstar-crypt",
                    "--key-file",
                    "-",
                ])
                .arg(&root)
                .input(self.passphrase)
                .go()?;
            self.run("format.luks-open", "cryptsetup")
                .args([
                    "open",
                    "--type",
                    "luks2",
                    "--allow-discards",
                    "--key-file",
                    "-",
                    &root,
                    LUKS_NAME,
                ])
                .input(self.passphrase)
                .go()?;
            let mapped = format!("/dev/mapper/{LUKS_NAME}");
            self.root(&mapped, &mapped, true, m)?;
            m.crypttab = Some(format!(
                "# <name> <device> <key> <options>\n{LUKS_NAME} {} none luks,discard,x-initrd.attach\n",
                self.uuid(&root)?
            ));
            let boot = self
                .part(l, Role::Boot)
                .ok_or_else(|| fault("format.layout", "boot"))?;
            self.boot(&boot, m)?;
        } else {
            self.root(&root, "", true, m)?;
        }
        self.esps(m)?;
        self.bios_disks(m);
        Ok(())
    }

    fn boot(&self, partition: &str, m: &mut Mounted) -> Result<()> {
        self.run("format.ext4", "mkfs.ext4")
            .args(["-q", "-F", "-L", "pinkstar-boot", partition])
            .go()?;
        self.mount(partition, "/boot", "noatime")?;
        m.fstab.push(FsEntry::new(
            self.uuid(partition)?,
            "/boot",
            "ext4",
            "noatime",
            2,
        ));
        Ok(())
    }

    fn manual(&self, mounts: &[kosmos_core::plan::Mount], m: &mut Mounted) -> Result<()> {
        let get = |p: MountPoint| mounts.iter().find(|m| m.point == p);
        let root = get(MountPoint::Root).ok_or_else(|| fault("format.layout", "root"))?;
        self.root(&root.partition, "", get(MountPoint::Home).is_none(), m)?;
        if let Some(b) = get(MountPoint::Boot) {
            if b.format {
                self.boot(&b.partition, m)?;
            } else {
                let kind = self.blkid("TYPE", &b.partition)?;
                self.mount(&b.partition, "/boot", "defaults")?;
                m.fstab.push(FsEntry::new(
                    self.uuid(&b.partition)?,
                    "/boot",
                    &kind,
                    "defaults",
                    2,
                ));
            }
        }
        if let Some(h) = get(MountPoint::Home) {
            if h.format {
                self.mkfs(self.plan.storage.filesystem, &h.partition)?;
            }
            let kind = self.blkid("TYPE", &h.partition)?;
            self.mount(&h.partition, "/home", "noatime")?;
            let pass = if kind == "btrfs" { 0 } else { 2 };
            m.fstab.push(FsEntry::new(
                self.uuid(&h.partition)?,
                "/home",
                &kind,
                "noatime",
                pass,
            ));
        }
        if let Some(e) = get(MountPoint::Efi).filter(|_| self.uefi) {
            if e.format {
                self.mkfs_vfat(&e.partition)?;
            }
            let uuid = self.blkid("UUID", &e.partition)?;
            self.mount(&e.partition, "/boot/efi", "umask=0077")?;
            m.fstab.push(FsEntry::new(
                format!("UUID={uuid}"),
                "/boot/efi",
                "vfat",
                "umask=0077,nofail,x-systemd.device-timeout=10s",
                1,
            ));
            m.esps.push(Esp {
                partition: e.partition.clone(),
                uuid,
                own: e.format,
            });
        }
        if !self.uefi {
            // GRUB goes to the start of the disk that holds /boot.
            let part = get(MountPoint::Boot).unwrap_or(root).partition.clone();
            let disk = self
                .disks
                .iter()
                .find(|d| d.partitions.iter().any(|p| p.path == part))
                .ok_or_else(|| fault("format.disk", &part))?;
            m.bios_disks.push(disk.path.clone());
        }
        Ok(())
    }

    /// Names for `zpool create` that stay the same when the disks are
    /// plugged in elsewhere.
    fn stable(&self, partition: &str) -> String {
        let real = PathBuf::from(partition);
        let mut found: Vec<String> = Vec::new();
        for dir in ["/dev/disk/by-id", "/dev/disk/by-partuuid"] {
            let mut here: Vec<String> = fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| fs::canonicalize(e.path()).is_ok_and(|p| p == real))
                .filter_map(|e| e.path().to_str().map(str::to_owned))
                .collect();
            // The names with the model come before bare numbers (wwn-, eui.).
            here.sort_by_key(|n| {
                (
                    n.contains("/wwn-") || n.contains("eui.") || n.contains("nvme-nvme."),
                    n.len(),
                )
            });
            found.extend(here);
        }
        found
            .into_iter()
            .next()
            .unwrap_or_else(|| partition.to_owned())
    }

    fn pools(&self, m: &mut Mounted) -> Result<()> {
        let listed = self
            .run("format.zpool-list", "zpool")
            .arg("import")
            .read()
            .unwrap_or_default();
        let pools = pool_names(&importable(&listed));
        let devices = |role: Role| -> Result<Vec<String>> {
            self.layouts
                .iter()
                .map(|l| {
                    self.part(l, role)
                        .map(|p| self.stable(&p))
                        .ok_or_else(|| fault("format.layout", role.title()))
                })
                .collect()
        };
        // Known before the pools are made, so the new system owns them.
        let hostid = Path::new("/etc/hostid");
        if !hostid.exists() {
            self.run("format.hostid", "zgenhostid").go()?;
        }
        let st = &self.plan.storage;
        let mut r = self.run("format.zpool", "zpool").args(root_pool(
            &pools,
            st.encrypt,
            st.raid,
            &devices(Role::RootPool)?,
        ));
        if st.encrypt {
            r = r.input(format!("{0}\n{0}\n", self.passphrase));
        }
        r.go()?;
        let zfs = |args: &[&str]| self.run("format.zfs", "zfs").args(args).go();
        let base = format!("{}/ROOT", pools.root);
        let root = pools.root_dataset();
        zfs(&[
            "create",
            "-o",
            "canmount=off",
            "-o",
            "mountpoint=none",
            &base,
        ])?;
        zfs(&[
            "create",
            "-o",
            "canmount=noauto",
            "-o",
            "mountpoint=/",
            &root,
        ])?;
        zfs(&["mount", &root])?;
        zfs(&["create", &format!("{}/home", pools.root)])?;
        self.run("format.zpool", "zpool")
            .args(["set", &format!("bootfs={root}"), &pools.root])
            .go()?;
        self.run("format.bpool", "zpool")
            .args(boot_pool(&pools, &devices(Role::BootPool)?))
            .go()?;
        zfs(&[
            "create",
            "-o",
            "canmount=off",
            "-o",
            "mountpoint=none",
            &format!("{}/BOOT", pools.boot),
        ])?;
        let boot = pools.boot_dataset();
        zfs(&["create", "-o", "mountpoint=legacy", &boot])?;
        let at = inside("/boot");
        fs::create_dir_all(&at).at("format.mkdir", &at)?;
        self.run("format.mount", "mount")
            .args(["-t", "zfs", &boot])
            .arg(at)
            .go()?;
        m.fstab.push(FsEntry::new(
            &boot,
            "/boot",
            "zfs",
            "nodev,relatime,x-systemd.requires=zfs-import.target",
            0,
        ));
        debug_assert!(root.ends_with(ROOT_DATASET));
        m.pools = Some(pools);
        self.esps(m)?;
        self.bios_disks(m);
        Ok(())
    }

    pub fn swapfile(&self) -> Result<()> {
        let Swap::File { mib } = self.plan.swap else {
            return Ok(());
        };
        let path = inside("/swapfile");
        if self.plan.storage.filesystem == Filesystem::Btrfs {
            return self
                .run("configure.swap", "btrfs")
                .args(["filesystem", "mkswapfile", "--size", &format!("{mib}m")])
                .arg(path)
                .go();
        }
        self.run("configure.swap", "fallocate")
            .args(["-l", &format!("{mib}MiB")])
            .arg(&path)
            .go()?;
        self.run("configure.swap", "chmod")
            .arg("600")
            .arg(&path)
            .go()?;
        self.run("configure.swap", "mkswap").arg(path).go()
    }
}

/// `/boot` is `/run/kosmos/target/boot`.
pub fn inside(point: &str) -> PathBuf {
    let rest = point.trim_start_matches('/');
    if rest.is_empty() {
        PathBuf::from(TARGET)
    } else {
        Path::new(TARGET).join(rest)
    }
}

/// Unmounts everything and gives the disks back. Also runs after errors,
/// so nothing in here depends on how far the installation came.
pub fn release(log: &Shared, pools: Option<&Pools>) -> Result<()> {
    let mounts = || -> Vec<String> {
        let text = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        let mut v: Vec<String> = text
            .lines()
            .filter_map(|l| l.split(' ').nth(1))
            .filter(|p| Path::new(p).starts_with(TARGET))
            .map(|p| p.replace("\\040", " "))
            .collect();
        v.reverse();
        v
    };
    let mut last = Ok(());
    for attempt in 0..5 {
        let open = mounts();
        if open.is_empty() {
            last = Ok(());
            break;
        }
        if attempt > 0 {
            thread::sleep(Duration::from_millis(500));
        }
        for m in open {
            last = Run::new(log, "finish.umount", "umount").arg(m).go();
        }
    }
    if let Some(p) = pools {
        for pool in [&p.boot, &p.root] {
            let there = Run::new(log, "finish.zpool", "zpool")
                .args(["list", "-H", "-o", "name", pool])
                .quiet()
                .ok();
            if there {
                let e = Run::new(log, "finish.export", "zpool")
                    .args(["export", pool])
                    .go();
                last = last.and(e);
            }
        }
    }
    if Path::new("/dev/mapper").join(LUKS_NAME).exists() {
        let e = Run::new(log, "finish.luks", "cryptsetup")
            .args(["close", LUKS_NAME])
            .go();
        last = last.and(e);
    }
    last
}

/// The layout for the plan, as the summary showed it.
pub fn layouts(plan: &Plan, disks: &[Disk], uefi: bool) -> Result<Vec<DiskLayout>> {
    layout::compute(plan, disks, uefi).map_err(|e| fault("preflight.layout", format!("{e:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("/dev/disk/by-id/d{i}")).collect()
    }

    #[test]
    fn a_mirror_of_two() {
        let p = pool_names(&[]);
        let r = root_pool(&p, false, Raid::Mirror, &dev(2)).join(" ");
        assert!(
            r.ends_with("pinkstar mirror /dev/disk/by-id/d0 /dev/disk/by-id/d1"),
            "{r}"
        );
        assert!(!r.contains("encryption"));
        let b = boot_pool(&p, &dev(2)).join(" ");
        assert!(
            b.contains("compatibility=grub2")
                && b.ends_with("pinkboot mirror /dev/disk/by-id/d0 /dev/disk/by-id/d1")
        );
    }

    #[test]
    fn other_levels() {
        let p = pool_names(&[]);
        let r = root_pool(&p, true, Raid::Raid10, &dev(4)).join(" ");
        assert!(
            r.contains("d0 /dev/disk/by-id/d1 mirror /dev/disk/by-id/d2")
                && r.contains("keyformat=passphrase")
        );
        // /boot is mirrored on every disk, also with RAID-Z.
        assert!(boot_pool(&p, &dev(3)).join(" ").contains("pinkboot mirror"));
        let one = boot_pool(&p, &dev(1)).join(" ");
        assert!(one.ends_with("pinkboot /dev/disk/by-id/d0"), "{one}");
    }

    #[test]
    fn a_pool_of_another_disk_keeps_its_name() {
        let text = "   pool: pinkstar\n     id: 1\n  state: ONLINE\n\n   pool: tank\n";
        assert_eq!(importable(text), ["pinkstar", "tank"]);
        assert_eq!(pool_names(&importable(text)).root, "pinkstar2");
        assert_eq!(pool_names(&["pinkboot".into()]).boot, "pinkboot2");
    }

    #[test]
    fn paths_stay_inside_the_target() {
        assert_eq!(inside("/"), Path::new(TARGET));
        assert_eq!(
            inside("/boot/efi"),
            Path::new("/run/kosmos/target/boot/efi")
        );
    }
}

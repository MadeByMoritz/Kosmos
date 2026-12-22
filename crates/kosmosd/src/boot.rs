// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Kernel image, GRUB and the entries of the firmware. On a mirror every
//! disk can start the system alone.

use std::fs;
use std::path::Path;

use crate::files;
use crate::install::{tree, write, Job};
use crate::run::{fault, At, Result, Run};
use crate::storage::{inside, Esp};

const ID: &str = "pinkstaros";
const TITLE: &str = "PinkStarOS";
/// Sets up the boot menu of Sputnik; there with the package `sputnik-grub`.
const THEME_TOOL: &str = "/usr/sbin/sputnik-grub-theme";

pub fn install(job: &Job) -> Result<()> {
    let log = job.log;
    write(
        "/etc/initramfs-tools/update-initramfs.conf",
        "update_initramfs=yes\n",
        0o644,
    )?;
    if job.plan.storage.encrypt {
        // The passphrase is typed with the layout the user chose.
        write(
            "/etc/initramfs-tools/conf.d/kosmos-keyboard",
            "KEYMAP=y\n",
            0o644,
        )?;
        if job.plan.is_zfs() {
            // Under this name Sputnik's splash sees that a passphrase is
            // needed, as it does with LUKS, and leaves the screen alone.
            write(
                "/etc/initramfs-tools/conf.d/cryptsetup",
                "# ZFS asks for the passphrase on the text console.\n",
                0o644,
            )?;
        }
    }
    if let Some(p) = &job.mounted.pools {
        for pool in [&p.root, &p.boot] {
            Run::new(log, "boot.cachefile", "zpool")
                .args(["set", "cachefile=/etc/zfs/zpool.cache", pool])
                .go()?;
        }
        let cache =
            fs::read("/etc/zfs/zpool.cache").at("boot.cachefile", "/etc/zfs/zpool.cache")?;
        write("/etc/zfs/zpool.cache", cache, 0o644)?;
    }
    if job.mounted.esps.len() > 1 {
        let list: String = job
            .mounted
            .esps
            .iter()
            .map(|e| format!("{}\n", e.uuid))
            .collect();
        write(
            "/etc/pinkstaros/esp.list",
            format!(
                "# UUIDs of the EFI system partitions pinkstaros-esp-sync keeps equal.\n{list}"
            ),
            0o644,
        )?;
    }
    log.part(0.05);
    log.detail("initramfs");
    job.inside("boot.initramfs", "update-initramfs")
        .args(["-c", "-k", "all"])
        .go()?;
    log.part(0.7);
    log.detail("GRUB");
    if job.machine.uefi {
        efi(job)?;
    } else {
        for d in &job.mounted.bios_disks {
            grub_install(job)
                .args(["--target=i386-pc", "--recheck", d])
                .go()?;
        }
    }
    log.part(0.85);
    // The packages came before GRUB had its directory, so Sputnik could
    // not set its menu up then and left it for later. This is later.
    if inside(THEME_TOOL).exists() {
        grub(job, "boot.theme", THEME_TOOL)
            .args(["install", "--no-update", "--quiet"])
            .go()?;
    }
    // Written as the system itself will write it later, in its language:
    // GRUB decides by LANG whether the menu loads its translations.
    grub(job, "boot.update-grub", "update-grub")
        .env("LANG", &job.plan.locale)
        .env("LC_ALL", &job.plan.locale)
        .go()?;
    if job.mounted.esps.len() > 1 {
        job.inside("boot.esp-sync", "/usr/sbin/pinkstaros-esp-sync")
            .arg("--all")
            .go()?;
    }
    Ok(())
}

/// GRUB otherwise prints the short names of the disks in a pool, which it
/// then fails to find.
fn grub<'a>(job: &'a Job, code: &str, program: &str) -> Run<'a> {
    job.inside(code, program).env("ZPOOL_VDEV_NAME_PATH", "1")
}

fn grub_install<'a>(job: &'a Job) -> Run<'a> {
    grub(job, "boot.grub-install", "grub-install")
}

fn efi(job: &Job) -> Result<()> {
    let first = job
        .mounted
        .esps
        .first()
        .ok_or_else(|| fault("boot.esp", "none"))?;
    let mut args = vec![
        "--target=x86_64-efi".to_owned(),
        "--efi-directory=/boot/efi".into(),
        format!("--bootloader-id={ID}"),
        "--recheck".into(),
        "--no-nvram".into(),
    ];
    if job.mounted.pools.is_some() {
        // Without this Debian's grub-install takes the signed image if it is
        // there, and that one cannot read ZFS.
        args.push("--no-uefi-secure-boot".into());
    }
    grub_install(job).args(args).go()?;
    if job.mounted.pools.is_none() {
        signed_config()?;
    }
    if first.own {
        fallback()?;
    }
    // In reverse, as every new entry goes to the front of the boot order.
    for (i, e) in job.mounted.esps.iter().enumerate().rev() {
        entry(job, e, i)?;
    }
    Ok(())
}

/// The signed GRUB of Debian looks for its configuration in `EFI/debian`.
/// `grub-install` writes that file next to the loader only.
fn signed_config() -> Result<()> {
    let own = inside(&format!("/boot/efi/EFI/{ID}/grub.cfg"));
    let text = fs::read(&own).at("boot.grub-cfg", &own)?;
    let debian = "/boot/efi/EFI/debian/grub.cfg";
    // A Debian next to PinkStarOS keeps its own.
    if inside(debian).exists() {
        return Ok(());
    }
    write(debian, text, 0o600)
}

/// `EFI/BOOT/BOOTX64.EFI`, for firmware that forgets its entries.
fn fallback() -> Result<()> {
    let dir = inside(&format!("/boot/efi/EFI/{ID}"));
    let to = inside("/boot/efi/EFI/BOOT");
    fs::create_dir_all(&to).at("boot.fallback", &to)?;
    let copy = |from: &str, name: &str| -> Result<()> {
        fs::copy(dir.join(from), to.join(name))
            .at("boot.fallback", dir.join(from))
            .map(|_| ())
    };
    if dir.join("shimx64.efi").exists() {
        copy("shimx64.efi", "BOOTX64.EFI")?;
        copy("grubx64.efi", "grubx64.efi")?;
        if dir.join("mmx64.efi").exists() {
            copy("mmx64.efi", "mmx64.efi")?;
        }
    } else {
        copy("grubx64.efi", "BOOTX64.EFI")?;
    }
    Ok(())
}

/// Disk and number of a partition: `/dev/nvme0n1p2` is `/dev/nvme0n1`, 2.
fn split(partition: &str) -> Option<(String, String)> {
    let name = Path::new(partition).file_name()?.to_str()?;
    let sys = fs::canonicalize(Path::new("/sys/class/block").join(name)).ok()?;
    let number = fs::read_to_string(sys.join("partition"))
        .ok()?
        .trim()
        .to_owned();
    let disk = sys.parent()?.file_name()?.to_str()?;
    Some((format!("/dev/{disk}"), number))
}

fn entry_title(index: usize) -> String {
    if index == 0 {
        TITLE.to_owned()
    } else {
        format!("{TITLE} ({})", index + 1)
    }
}

/// Boot numbers of earlier entries with one of our titles on the same
/// partition, out of the listing of `efibootmgr`.
fn stale<'a>(listing: &'a str, title: &str) -> Vec<&'a str> {
    listing
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("Boot")?;
            let number = rest.get(..4)?;
            let text = rest.get(4..)?.trim_start_matches('*').trim_start();
            let name = text.split('\t').next()?.trim_end();
            (number.bytes().all(|b| b.is_ascii_hexdigit()) && name == title).then_some(number)
        })
        .collect()
}

fn entry(job: &Job, esp: &Esp, index: usize) -> Result<()> {
    let log = job.log;
    let (disk, number) =
        split(&esp.partition).ok_or_else(|| fault("boot.entry", &esp.partition))?;
    let title = entry_title(index);
    let loader = if inside(&format!("/boot/efi/EFI/{ID}/shimx64.efi")).exists() {
        "shimx64.efi"
    } else {
        "grubx64.efi"
    };
    if let Ok(listing) = Run::new(log, "boot.efibootmgr", "efibootmgr").read() {
        for n in stale(&listing, &title) {
            let _ = Run::new(log, "boot.efibootmgr", "efibootmgr")
                .args(["-q", "-b", n, "-B"])
                .go();
        }
    }
    let made = Run::new(log, "boot.efibootmgr", "efibootmgr")
        .args([
            "-q", "--create", "--disk", &disk, "--part", &number, "--label", &title, "--loader",
        ])
        .arg(format!("\\EFI\\{ID}\\{loader}"))
        .go();
    match made {
        // Firmware with a full or broken memory still finds the fallback.
        Err(_) if esp.own => {
            log.note(orbit_i18n::mark(
                "Die Firmware hat den Starteintrag nicht angenommen. Falls PinkStarOS nicht von selbst startet, im Startmenü der Firmware das Laufwerk wählen.",
            ));
            Ok(())
        }
        r => r,
    }
}

pub fn verify(job: &Job) -> Result<()> {
    let kernel = job.kernel()?;
    let mut need = vec![
        format!("/boot/vmlinuz-{kernel}"),
        format!("/boot/initrd.img-{kernel}"),
        "/boot/grub/grub.cfg".into(),
    ];
    if job.machine.uefi {
        need.push(format!("/boot/efi/EFI/{ID}/grubx64.efi"));
    } else {
        need.push("/boot/grub/i386-pc/core.img".into());
    }
    for f in &need {
        let path = inside(f);
        let size = fs::metadata(&path).at("verify.boot", &path)?.len();
        if size == 0 {
            return Err(fault("verify.boot", format!("{f}: 0 B")));
        }
    }
    let cfg = fs::read_to_string(inside("/boot/grub/grub.cfg")).at("verify.boot", "grub.cfg")?;
    if !cfg.contains(&format!("vmlinuz-{kernel}")) {
        return Err(fault("verify.grub", "no entry for the kernel"));
    }
    if inside(THEME_TOOL).exists() && !names_theme(&cfg) {
        return Err(fault("verify.grub", "the menu of Sputnik is not set up"));
    }
    if let Some(p) = &job.mounted.pools {
        if !cfg.contains(&format!("root=ZFS={}", p.root_dataset())) {
            return Err(fault("verify.grub", "no root=ZFS"));
        }
        let list = job
            .inside("verify.initramfs", "lsinitramfs")
            .arg(format!("/boot/initrd.img-{kernel}"))
            .read()?;
        if !list.lines().any(|l| l.contains("/zfs.ko")) {
            return Err(fault("verify.initramfs", "zfs.ko is missing"));
        }
    }
    if job.mounted.crypttab.is_some() {
        let list = job
            .inside("verify.initramfs", "lsinitramfs")
            .arg(format!("/boot/initrd.img-{kernel}"))
            .read()?;
        if !list.lines().any(|l| l.ends_with("sbin/cryptsetup")) {
            return Err(fault("verify.initramfs", "cryptsetup is missing"));
        }
    }
    job.inside("verify.fstab", "findmnt")
        .args(["--verify", "--tab-file", "/etc/fstab"])
        .go()?;
    let entries = files::fstab(&job.mounted.fstab);
    job.log.line(format!(
        "{} entries in fstab, {} files on the ESP",
        entries.lines().count() - 2,
        tree(&inside("/boot/efi")).len()
    ));
    Ok(())
}

/// Whether the menu written by `update-grub` shows Sputnik's theme.
fn names_theme(cfg: &str) -> bool {
    cfg.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with("set theme=") && l.contains("/themes/sputnik/")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_whether_the_menu_has_its_theme() {
        let with = "insmod gfxmenu\n  loadfont ($root)/boot/grub/themes/sputnik/beat-24.pf2\nset theme=($root)/boot/grub/themes/sputnik/theme-de.txt\nexport theme\n";
        let pool = "set theme=($root)/BOOT/pinkstaros@/grub/themes/sputnik/theme-en.txt\n";
        let plain = "### BEGIN /etc/grub.d/05_debian_theme ###\nset menu_color_normal=cyan/blue\n# set theme=/boot/grub/themes/sputnik/theme-de.txt\n";
        assert!(names_theme(with));
        assert!(names_theme(pool));
        assert!(!names_theme(plain));
        assert!(!names_theme(
            "set theme=($root)/boot/grub/themes/other/theme.txt\n"
        ));
    }

    #[test]
    fn finds_old_entries() {
        let text = "BootCurrent: 0001\nBootOrder: 0001,0000\nBoot0000* PinkStarOS\tHD(2,GPT,…)/File(…)\nBoot0001* PinkStarOS (2)\tHD(…)\nBoot000A  debian\tHD\n";
        assert_eq!(stale(text, "PinkStarOS"), ["0000"]);
        assert_eq!(stale(text, "PinkStarOS (2)"), ["0001"]);
        assert_eq!(stale(text, "debian"), ["000A"]);
        assert_eq!(entry_title(1), "PinkStarOS (2)");
    }
}

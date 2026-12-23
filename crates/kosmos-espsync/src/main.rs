// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Firmware cannot read a ZFS mirror, so every disk of one has an EFI
//! system partition of its own. This program copies `/boot/efi` to the
//! others after every package change, and mounts another one there when the
//! disk with the first is gone.
//!
//! The list of partitions is `/etc/pinkstaros/esp.list`. Without that file
//! there is nothing to do.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const LIST: &str = "/etc/pinkstaros/esp.list";
const ESP: &str = "/boot/efi";
const WORK: &str = "/run/pinkstaros-esp-sync";

fn main() -> ExitCode {
    let mode = arguments().nth(1).unwrap_or_default();
    let result = match mode.as_str() {
        "--mount" => mount_any().map(|()| 0),
        // At the end of the installation a missing partition is an error.
        "--all" => sync(true),
        "" => sync(false),
        _ => {
            eprintln!("pinkstaros-esp-sync [--all | --mount]");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(0) => ExitCode::SUCCESS,
        Ok(n) => {
            println!("pinkstaros-esp-sync: {n} files updated");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("pinkstaros-esp-sync: {e}");
            ExitCode::FAILURE
        }
    }
}

/// UUIDs of FAT file systems look like `1A2B-3C4D`.
fn parse(list: &str) -> Vec<String> {
    list.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| l.len() == 9 && l.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .map(str::to_owned)
        .collect()
}

fn list() -> io::Result<Vec<String>> {
    match fs::read_to_string(LIST) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        r => r.map(|t| parse(&t)),
    }
}

fn device(uuid: &str) -> Option<PathBuf> {
    if let Ok(p) = fs::canonicalize(Path::new("/dev/disk/by-uuid").join(uuid)) {
        return Some(p);
    }
    // Without udev, as inside the installer.
    let out = Command::new("blkid")
        .args(["-U", uuid])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let path = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim());
    path.exists().then_some(path)
}

/// The device behind a mount point.
fn mounted(point: &str, mounts: &str) -> Option<PathBuf> {
    mounts.lines().rev().find_map(|l| {
        let mut f = l.split(' ');
        let source = f.next()?;
        (f.next()? == point && source.starts_with('/')).then(|| PathBuf::from(source))
    })
}

fn esp_now() -> Option<PathBuf> {
    mounted(
        ESP,
        &fs::read_to_string("/proc/self/mounts").unwrap_or_default(),
    )
}

fn run(program: &str, args: &[&str]) -> io::Result<()> {
    let s = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .status()?;
    if s.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program}: {s}")))
    }
}

/// With the first disk gone GRUB updates would have no place to go.
fn mount_any() -> io::Result<()> {
    if esp_now().is_some() {
        return Ok(());
    }
    for uuid in list()? {
        if let Some(d) = device(&uuid) {
            if run(
                "mount",
                &["-t", "vfat", "-o", "umask=0077", &d.to_string_lossy(), ESP],
            )
            .is_ok()
            {
                return Ok(());
            }
        }
    }
    Ok(())
}

fn sync(all: bool) -> io::Result<usize> {
    let uuids = list()?;
    if uuids.len() < 2 {
        return Ok(0);
    }
    mount_any()?;
    let Some(from) = esp_now() else {
        return Err(io::Error::other(format!("{ESP} is not mounted")));
    };
    // Started by BIOS there is no loader for UEFI to keep equal.
    if !Path::new(ESP).join("EFI").exists() {
        return Ok(0);
    }
    let mut changed = 0;
    for uuid in uuids {
        let Some(d) = device(&uuid) else {
            if all {
                return Err(io::Error::other(format!("{uuid} is missing")));
            }
            eprintln!("pinkstaros-esp-sync: {uuid} is missing, skipped");
            continue;
        };
        if d == from {
            continue;
        }
        fs::create_dir_all(WORK)?;
        run(
            "mount",
            &["-t", "vfat", "-o", "umask=0077", &d.to_string_lossy(), WORK],
        )?;
        let r = mirror(&Path::new(ESP).join("EFI"), &Path::new(WORK).join("EFI"));
        run("umount", &[WORK])?;
        changed += r?;
    }
    Ok(changed)
}

fn files(dir: &Path) -> io::Result<BTreeSet<PathBuf>> {
    let mut out = BTreeSet::new();
    let mut open = vec![dir.to_owned()];
    while let Some(d) = open.pop() {
        for e in fs::read_dir(d)? {
            let e = e?;
            if e.file_type()?.is_dir() {
                open.push(e.path());
            } else if let Ok(p) = e.path().strip_prefix(dir) {
                out.insert(p.to_owned());
            }
        }
    }
    Ok(out)
}

fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let (Ok(x), Ok(y)) = (fs::metadata(a), fs::metadata(b)) else {
        return Ok(false);
    };
    Ok(x.len() == y.len() && fs::read(a)? == fs::read(b)?)
}

/// Makes `to` equal to `from`. A file is complete under another name before
/// it takes its place, so a power cut leaves the old loader working.
fn mirror(from: &Path, to: &Path) -> io::Result<usize> {
    let want = files(from)?;
    let mut changed = 0;
    for f in &want {
        let (source, target) = (from.join(f), to.join(f));
        if same(&source, &target)? {
            continue;
        }
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        let part = target.with_extension("new");
        let mut out = fs::File::create(&part)?;
        out.write_all(&fs::read(&source)?)?;
        out.sync_all()?;
        fs::rename(&part, &target)?;
        changed += 1;
    }
    for f in files(to)?.difference(&want) {
        fs::remove_file(to.join(f))?;
        changed += 1;
    }
    Ok(changed)
}

/// The command line like `std::env::args`. That one ends the program with a
/// panic when an argument is not UTF-8; here such an argument arrives in a
/// readable form and is answered like any other unknown argument.
fn arguments() -> impl ExactSizeIterator<Item = String> {
    std::env::args_os().map(|argument| argument.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_mounts() {
        assert_eq!(
            parse("# UUIDs\n1A2B-3C4D\n\nrm -rf x\n5E6F-7A8B # two\n"),
            ["1A2B-3C4D", "5E6F-7A8B"]
        );
        let m = "/dev/sda2 /boot/efi vfat rw 0 0\nsystemd-1 /boot/efi autofs rw 0 0\n";
        assert_eq!(mounted("/boot/efi", m), Some("/dev/sda2".into()));
        assert_eq!(mounted("/boot", m), None);
    }

    #[test]
    fn copies_changes_and_removes_leftovers() -> io::Result<()> {
        let base = std::env::temp_dir().join(format!("espsync-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        fs::create_dir_all(a.join("BOOT"))?;
        fs::create_dir_all(b.join("old"))?;
        fs::write(a.join("BOOT/BOOTX64.EFI"), "eins")?;
        fs::write(b.join("old/grubx64.efi"), "alt")?;
        assert_eq!(mirror(&a, &b)?, 2);
        assert_eq!(fs::read_to_string(b.join("BOOT/BOOTX64.EFI"))?, "eins");
        assert!(!b.join("old/grubx64.efi").exists());
        assert_eq!(mirror(&a, &b)?, 0);
        fs::write(a.join("BOOT/BOOTX64.EFI"), "zwei")?;
        assert_eq!(mirror(&a, &b)?, 1);
        fs::remove_dir_all(base)
    }
}

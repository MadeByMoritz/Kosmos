// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The installation, step by step. After an error everything is unmounted
//! and the log stays readable; nothing is retried on its own.

use std::fs;
use std::io::Read;
use std::os::unix::fs::{symlink, DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use kosmos_core::catalog::{self, Situation};
use kosmos_core::check;
use kosmos_core::plan::{Plan, Profile, Secrets, Swap};
use kosmos_core::proto::{Machine, Phase, Step};

use crate::boot;
use crate::files;
use crate::machine::{self, MEDIUM};
use crate::run::{fault, At, Result, Run};
use crate::state::Shared;
use crate::storage::{self, inside, Mounted, Storage, TARGET};

const CANCELLED: &str = "cancelled";

/// Where the medium shows up inside the new system.
const MEDIUM_INSIDE: &str = "/run/kosmos/medium";

pub struct Job<'a> {
    pub log: &'a Shared,
    pub plan: &'a Plan,
    pub machine: Machine,
    pub situation: Situation,
    pub mounted: Mounted,
}

pub fn run(log: &Shared, plan: Plan, secrets: Secrets) {
    let _ = fs::create_dir_all("/run/kosmos");
    if let Ok(f) = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open("/run/kosmos/install.log")
    {
        log.log_to(f);
    }
    log.line(format!("Kosmos {}", env!("CARGO_PKG_VERSION")));
    log.line(serde_json::to_string(&plan).unwrap_or_default());
    let mut pools = None;
    match steps(log, &plan, secrets, &mut pools) {
        Ok(()) => log.end(Phase::Done, None),
        Err(f) => {
            log.line(format!("! {}: {}", f.code, f.detail));
            let _ = storage::release(log, pools.as_ref());
            if f.code == CANCELLED {
                log.end(Phase::Cancelled, None);
            } else {
                log.end(Phase::Failed, Some(f));
            }
        }
    }
}

fn steps(
    log: &Shared,
    plan: &Plan,
    secrets: Secrets,
    pools: &mut Option<files::Pools>,
) -> Result<()> {
    let next = |step: Step| -> Result<()> {
        if log.cancelled() {
            return Err(fault(CANCELLED, ""));
        }
        log.step(step);
        Ok(())
    };
    next(Step::Preflight)?;
    let machine = machine::read(log)?;
    if let Some(p) = check::check(plan, &machine, Some(&secrets))
        .iter()
        .find(|p| !p.is_warning())
    {
        return Err(fault("preflight.check", p.text()));
    }
    let situation = Situation {
        uefi: machine.uefi,
        other_systems: other_systems(plan, &machine),
        qemu: matches!(machine.virt.as_str(), "qemu" | "kvm"),
    };
    // Left over from an attempt before this one.
    storage::release(log, None)?;
    verify_medium(log)?;

    let storage = Storage {
        log,
        plan,
        passphrase: &secrets.disk,
        disks: &machine.disks,
        uefi: machine.uefi,
        layouts: storage::layouts(plan, &machine.disks, machine.uefi)?,
    };
    next(Step::Partition)?;
    // The last moment to notice that a disk was swapped.
    let now = kosmos_core::disks::read().map_err(|e| fault("partition.lsblk", e))?;
    if kosmos_core::disks::generation(&now) != kosmos_core::disks::generation(&machine.disks) {
        return Err(fault("partition.changed", "disks changed"));
    }
    log.mutated();
    storage.partition()?;
    next(Step::Format)?;
    let mounted = storage.format();
    // Known even if the step stopped half way, so they are exported.
    *pools = match &mounted {
        Ok(m) => m.pools.clone(),
        Err(_) if plan.is_zfs() => Some(storage::pool_names(&[])),
        Err(_) => None,
    };
    let job = Job {
        log,
        plan,
        machine: machine.clone(),
        situation,
        mounted: mounted?,
    };

    next(Step::Base)?;
    job.base()?;
    job.enter()?;
    job.identity()?;
    storage.swapfile()?;
    next(Step::Packages)?;
    job.packages()?;
    next(Step::Configure)?;
    job.configure()?;
    next(Step::Account)?;
    job.accounts(&secrets)?;
    next(Step::Boot)?;
    boot::install(&job)?;
    next(Step::Verify)?;
    job.verify()?;
    // Too late to stop: from here on the system is complete.
    log.step(Step::Finish);
    job.leave()?;
    log.line("installed");
    job.keep_log()?;
    storage::release(log, pools.as_ref())
}

/// Something else that starts from a disk this plan leaves alone.
fn other_systems(plan: &Plan, m: &Machine) -> bool {
    let wiped: Vec<&str> = match &plan.storage.target {
        kosmos_core::plan::Target::WholeDisks { disks } => {
            disks.iter().map(|d| d.path.as_str()).collect()
        }
        _ => Vec::new(),
    };
    m.disks
        .iter()
        .filter(|d| !d.medium && !d.removable && !wiped.contains(&d.path.as_str()))
        .any(|d| {
            d.partitions
                .iter()
                .any(|p| !p.fstype.is_empty() && !p.is_esp())
        })
}

/// Every file the installation reads, against the checksums of the build.
fn verify_medium(log: &Shared) -> Result<()> {
    let sums = Path::new(MEDIUM).join("kosmos/SHA256SUMS");
    let total = fs::read_to_string(&sums)
        .at("preflight.medium", &sums)?
        .lines()
        .count()
        .max(1);
    let mut done = 0;
    Run::new(log, "preflight.medium", "sha256sum")
        .args(["--check", "--strict"])
        .arg(&sums)
        .dir(Path::new(MEDIUM))
        .lines(|l| {
            done += 1;
            log.part(done as f64 / total as f64);
            !l.ends_with(": OK")
        })
        .map(|_| ())
}

pub fn write(point: &str, text: impl AsRef<[u8]>, mode: u32) -> Result<()> {
    let path = inside(point);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).at("configure.mkdir", dir)?;
    }
    fs::write(&path, text).at("configure.write", &path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).at("configure.mode", &path)
}

fn link(to: &str, point: &str) -> Result<()> {
    let path = inside(point);
    let _ = fs::remove_file(&path);
    symlink(to, &path).at("configure.link", &path)
}

/// `42%` or a bare number at the end of a line of `unsquashfs`.
fn percent(line: &str) -> Option<f64> {
    let n = line.trim().trim_end_matches('%').rsplit(' ').next()?;
    n.parse::<f64>()
        .ok()
        .filter(|n| (0.0..=100.0).contains(n))
        .map(|n| n / 100.0)
}

/// `pmstatus:orbit-shell:42.5:Installing orbit-shell (amd64)`
fn apt_status(line: &str) -> Option<(f64, &str)> {
    let rest = line.strip_prefix("pmstatus:")?;
    let mut f = rest.splitn(3, ':');
    let package = f.next()?;
    let part = f.next()?.parse::<f64>().ok()? / 100.0;
    Some((part, package))
}

impl Job<'_> {
    pub fn inside(&self, code: &str, program: &str) -> Run<'_> {
        Run::inside(self.log, code, Path::new(TARGET), program)
    }

    pub fn desktop(&self) -> bool {
        self.plan.profile == Profile::Desktop
    }

    fn base(&self) -> Result<()> {
        let log = self.log;
        Run::new(log, "base.unsquashfs", "unsquashfs")
            .args(["-force", "-no-exit-code", "-percentage", "-dest", TARGET])
            .arg(Path::new(MEDIUM).join("live/base.squashfs"))
            .lines(|l| match percent(l) {
                Some(p) => {
                    log.part(p);
                    false
                }
                None => true,
            })?;
        let release = inside("/etc/os-release");
        fs::metadata(&release)
            .at("base.incomplete", &release)
            .map(|_| ())
    }

    /// The new system sees the devices and the medium, but nothing in it
    /// can start a service.
    fn enter(&self) -> Result<()> {
        let mount = |args: &[&str], point: &str| -> Result<()> {
            let at = inside(point);
            fs::create_dir_all(&at).at("base.mkdir", &at)?;
            Run::new(self.log, "base.mount", "mount")
                .args(args)
                .arg(at)
                .go()
        };
        mount(&["-t", "proc", "proc"], "/proc")?;
        mount(&["-t", "sysfs", "sysfs"], "/sys")?;
        if self.machine.uefi {
            mount(&["-t", "efivarfs", "efivarfs"], "/sys/firmware/efi/efivars")?;
        }
        mount(&["--bind", "/dev"], "/dev")?;
        mount(
            &[
                "-t",
                "devpts",
                "-o",
                "ptmxmode=0666,mode=0620,gid=5",
                "devpts",
            ],
            "/dev/pts",
        )?;
        mount(&["-t", "tmpfs", "-o", "mode=0755", "tmpfs"], "/run")?;
        if Path::new("/run/udev").exists() {
            // GRUB and os-prober look up disks there.
            mount(&["--bind", "/run/udev"], "/run/udev")?;
        }
        mount(&["--bind", MEDIUM], MEDIUM_INSIDE)?;
        write("/run/kosmos/lists/partial/.keep", "", 0o600)?;
        write(
            "/run/kosmos/sources.list",
            format!("deb [trusted=yes] file:{MEDIUM_INSIDE}/pool ./\n"),
            0o644,
        )?;
        write("/usr/sbin/policy-rc.d", "#!/bin/sh\nexit 101\n", 0o755)?;
        if let Ok(text) = fs::read("/etc/resolv.conf") {
            write("/run/kosmos/resolv.conf", text, 0o644)?;
        }
        // Built once at the end instead of after every package.
        write(
            "/etc/initramfs-tools/update-initramfs.conf",
            "update_initramfs=no\n",
            0o644,
        )
    }

    /// What packages ask for while they are set up.
    fn identity(&self) -> Result<()> {
        let p = self.plan;
        write("/etc/hostname", format!("{}\n", p.hostname), 0o644)?;
        write("/etc/hosts", files::hosts(&p.hostname), 0o644)?;
        write("/etc/fstab", files::fstab(&self.mounted.fstab), 0o644)?;
        if let Some(t) = &self.mounted.crypttab {
            write("/etc/crypttab", t, 0o600)?;
        }
        write("/etc/default/keyboard", files::keyboard(&p.keyboard), 0o644)?;
        write("/etc/locale.gen", files::locale_gen(&p.locale), 0o644)?;
        // Debian 13 keeps the file here and a link in the old place.
        write("/etc/locale.conf", format!("LANG={}\n", p.locale), 0o644)?;
        link("../locale.conf", "/etc/default/locale")?;
        self.inside("configure.locale", "locale-gen").go()?;
        link(
            &format!("/usr/share/zoneinfo/{}", p.timezone),
            "/etc/localtime",
        )?;
        write("/etc/timezone", format!("{}\n", p.timezone), 0o644)?;
        self.inside("configure.debconf", "debconf-set-selections")
            .input(format!(
                "tzdata tzdata/Areas select {}\ntzdata tzdata/Zones/{} select {}\n",
                p.timezone.split('/').next().unwrap_or(""),
                p.timezone.split('/').next().unwrap_or(""),
                p.timezone.split_once('/').map_or("", |z| z.1)
            ))
            .go()?;
        if p.is_zfs() {
            let hostid = fs::read("/etc/hostid").at("configure.hostid", "/etc/hostid")?;
            write("/etc/hostid", hostid, 0o644)?;
            write(
                "/etc/modprobe.d/zfs.conf",
                files::zfs_options(self.machine.memory),
                0o644,
            )?;
        }
        write(
            "/etc/default/grub.d/kosmos.cfg",
            files::grub(self.mounted.pools.as_ref(), self.situation.other_systems),
            0o644,
        )
    }

    fn apt(&self, args: &[&str], packages: &[&str]) -> Result<()> {
        let log = self.log;
        self.inside("packages.apt", "apt-get")
            .args(["-y", "-q"])
            .args([
                "-oDir::Etc::sourcelist=/run/kosmos/sources.list",
                "-oDir::Etc::sourceparts=/dev/null",
                "-oDir::State::lists=/run/kosmos/lists",
                "-oDir::Cache::pkgcache=",
                "-oDir::Cache::srcpkgcache=",
                "-oAPT::Sandbox::User=root",
                "-oAcquire::Languages=none",
                "-oDpkg::Use-Pty=0",
                "-oDpkg::Options::=--force-confdef",
                "-oDpkg::Options::=--force-confold",
                "-oDpkg::Options::=--force-unsafe-io",
            ])
            .progress("-oAPT::Status-Fd=")?
            .args(args)
            .args(packages)
            .lines(|l| {
                if let Some((part, package)) = apt_status(l) {
                    log.part(part);
                    log.detail(package);
                    return false;
                }
                !l.starts_with("dlstatus:") && !l.starts_with("(Reading database")
            })
            .map(|_| ())
    }

    fn packages(&self) -> Result<()> {
        let entries = catalog::chosen(self.plan, self.situation);
        let german = self.plan.locale.starts_with("de_");
        let (mut plain, mut full) = (Vec::new(), Vec::new());
        for e in &entries {
            if e.recommends {
                full.push(*e);
            } else {
                plain.push(*e);
            }
        }
        if self.plan.is_zfs() {
            // The module for this kernel is on the medium already. Building
            // it again would take minutes.
            write("/etc/dkms/no-autoinstall", "", 0o644)?;
        }
        if self.plan.profile == Profile::Desktop {
            // orbit-theme-cursors 1.1.7 links into it without making it.
            let icons = inside("/usr/share/icons/default");
            fs::create_dir_all(&icons).at("packages.icons", &icons)?;
        }
        if !self.machine.uefi {
            let disks = self.mounted.bios_disks.join(", ");
            self.inside("packages.debconf", "debconf-set-selections")
                .input(format!(
                    "grub-pc grub-pc/install_devices multiselect {disks}\ngrub-pc grub-pc/install_devices_empty boolean false\n"
                ))
                .go()?;
        }
        self.apt(&["update"], &[])?;
        let names = catalog::packages(&plain, german, self.desktop());
        if !names.is_empty() {
            self.apt(&["install", "--no-install-recommends"], &names)?;
        }
        if !full.is_empty() {
            self.apt(
                &["install", "--install-recommends"],
                &catalog::packages(&full, german, self.desktop()),
            )?;
        }
        if self.plan.is_zfs() {
            self.zfs_module()?;
        }
        if !self.machine.virt.is_empty() {
            self.drop_firmware()?;
        }
        Ok(())
    }

    /// Unpacks what `dkms` built when the medium was made.
    fn zfs_module(&self) -> Result<()> {
        let kernel = self.kernel()?;
        let archive = Path::new(MEDIUM).join(format!("kosmos/zfs-{kernel}.tar.zst"));
        Run::new(self.log, "packages.zfs", "tar")
            .args(["--extract", "--zstd", "--numeric-owner", "--file"])
            .arg(&archive)
            .args(["--directory", TARGET])
            .go()?;
        let _ = fs::remove_file(inside("/etc/dkms/no-autoinstall"));
        self.inside("packages.depmod", "depmod").arg(&kernel).go()?;
        let status = self
            .inside("packages.dkms", "dkms")
            .args(["status", "-m", "zfs", "-k", &kernel])
            .read()?;
        if !status.contains(": installed") {
            return Err(fault("packages.dkms", status));
        }
        Ok(())
    }

    /// The version of the only kernel of the new system.
    pub fn kernel(&self) -> Result<String> {
        let dir = inside("/usr/lib/modules");
        let mut v: Vec<String> = fs::read_dir(&dir)
            .at("packages.kernel", &dir)?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| inside(&format!("/boot/vmlinuz-{n}")).exists())
            .collect();
        v.sort();
        v.pop().ok_or_else(|| fault("packages.kernel", "none"))
    }

    /// A virtual machine has no use for half a gigabyte of firmware.
    fn drop_firmware(&self) -> Result<()> {
        let list = self
            .inside("packages.firmware", "dpkg-query")
            .args(["-W", "-f", "${db:Status-Status} ${Package}\\n"])
            .read()?;
        let names: Vec<&str> = list
            .lines()
            .filter_map(|l| l.strip_prefix("installed "))
            .filter(|p| p.starts_with("firmware-") || p.ends_with("-microcode"))
            // Orbit asks for this one.
            .filter(|p| *p != "firmware-sof-signed")
            .collect();
        if names.is_empty() {
            return Ok(());
        }
        self.apt(&["purge"], &names)
    }

    fn enable(&self, units: &[&str]) -> Result<()> {
        self.inside("configure.enable", "systemctl")
            .arg("enable")
            .args(units)
            .go()
    }

    fn configure(&self) -> Result<()> {
        let p = self.plan;
        if self.desktop() {
            self.enable(&["orbit-greeterd.service", "NetworkManager.service"])?;
            self.inside("configure.target", "systemctl")
                .args(["set-default", "graphical.target"])
                .go()?;
            if let Some(a) = &p.network.fixed {
                self.nm_profile(
                    &format!("{}.nmconnection", a.interface),
                    files::nm_fixed(a).as_bytes(),
                )?;
            }
            // The wireless network that was joined for the installation.
            if let Ok(text) =
                fs::read("/etc/NetworkManager/system-connections/kosmos-wifi.nmconnection")
            {
                self.nm_profile("wifi.nmconnection", &text)?;
            }
        } else {
            self.enable(&[
                "systemd-networkd.service",
                "systemd-resolved.service",
                "systemd-timesyncd.service",
            ])?;
            self.inside("configure.target", "systemctl")
                .args(["set-default", "multi-user.target"])
                .go()?;
            write(
                "/etc/systemd/network/20-kosmos.network",
                files::networkd(p.network.fixed.as_ref()),
                0o644,
            )?;
        }
        if inside("/usr/lib/systemd/systemd-resolved").exists() {
            link(
                "../run/systemd/resolve/stub-resolv.conf",
                "/etc/resolv.conf",
            )?;
        }
        if p.ssh.server {
            write(
                "/etc/ssh/sshd_config.d/10-kosmos.conf",
                files::sshd(p.ssh.passwords),
                0o644,
            )?;
            self.enable(&["ssh.service"])?;
        }
        if p.swap == Swap::Zram {
            write("/etc/systemd/zram-generator.conf", files::zram(), 0o644)?;
        }
        if p.auto_updates {
            write(
                "/etc/apt/apt.conf.d/20auto-upgrades",
                files::auto_upgrades(),
                0o644,
            )?;
        }
        if p.is_zfs() {
            self.enable(&[
                "zfs.target",
                "zfs-import.target",
                "zfs-import-cache.service",
                "zfs-mount.service",
                "zfs-zed.service",
            ])?;
        }
        write(
            "/etc/pinkstaros/install.json",
            format!(
                "{{\"installer\":\"Kosmos {}\",\"profile\":\"{}\"}}\n",
                env!("CARGO_PKG_VERSION"),
                if self.desktop() { "desktop" } else { "server" }
            ),
            0o644,
        )
    }

    fn nm_profile(&self, name: &str, text: &[u8]) -> Result<()> {
        write(
            &format!("/etc/NetworkManager/system-connections/{name}"),
            text,
            0o600,
        )
    }

    fn accounts(&self, secrets: &Secrets) -> Result<()> {
        let a = &self.plan.account;
        let groups = fs::read_to_string(inside("/etc/group")).at("account.group", "/etc/group")?;
        let wanted = [
            "sudo",
            "adm",
            "cdrom",
            "audio",
            "video",
            "plugdev",
            "netdev",
            "bluetooth",
            "lpadmin",
            "scanner",
            "docker",
        ];
        let mine: Vec<&str> = wanted
            .into_iter()
            .filter(|g| groups.lines().any(|l| l.split(':').next() == Some(g)))
            .collect();
        self.inside("account.useradd", "useradd")
            .args([
                "--create-home",
                "--shell",
                "/bin/bash",
                "--comment",
                &a.full_name,
                "--groups",
                &mine.join(","),
            ])
            .arg(&a.username)
            .go()?;
        let mut lines = format!("{}:{}\n", a.username, secrets.user);
        if self.plan.root_login {
            lines.push_str(&format!("root:{}\n", secrets.root));
        }
        self.inside("account.chpasswd", "chpasswd")
            .input(lines)
            .go()?;
        if !self.plan.root_login {
            self.inside("account.lock", "passwd")
                .args(["--lock", "root"])
                .go()?;
        }
        if self.plan.ssh.server && !self.plan.ssh.keys.is_empty() {
            let home = format!("/home/{}", a.username);
            let dir = inside(&format!("{home}/.ssh"));
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)
                .at("account.ssh", &dir)?;
            write(
                &format!("{home}/.ssh/authorized_keys"),
                self.plan.ssh.keys.join("\n") + "\n",
                0o600,
            )?;
            self.inside("account.chown", "chown")
                .args([
                    "-R",
                    &format!("{0}:{0}", a.username),
                    &format!("{home}/.ssh"),
                ])
                .go()?;
        }
        Ok(())
    }

    fn verify(&self) -> Result<()> {
        let audit = self.inside("verify.dpkg", "dpkg").arg("--audit").read()?;
        if !audit.trim().is_empty() {
            return Err(fault("verify.dpkg", audit));
        }
        boot::verify(self)?;
        self.inside("verify.passwd", "getent")
            .args(["passwd", &self.plan.account.username])
            .go()
    }

    /// Takes back everything the installation itself needed.
    fn leave(&self) -> Result<()> {
        for f in [
            "/usr/sbin/policy-rc.d",
            "/etc/dkms/no-autoinstall",
            "/var/lib/systemd/random-seed",
            "/var/lib/systemd/credential.secret",
        ] {
            let _ = fs::remove_file(inside(f));
        }
        // Empty means: make a new one at the first start.
        write("/etc/machine-id", "", 0o444)?;
        let _ = fs::remove_file(inside("/var/lib/dbus/machine-id"));
        self.inside("finish.clean", "apt-get").arg("clean").go()
    }

    fn keep_log(&self) -> Result<()> {
        let mut text = String::new();
        let from = Path::new("/run/kosmos/install.log");
        if fs::File::open(from)
            .and_then(|mut f| f.read_to_string(&mut text))
            .is_err()
        {
            text = self.log.all_lines();
        }
        write("/var/log/kosmos/install.log", text, 0o600)?;
        let plan = serde_json::to_string_pretty(self.plan).unwrap_or_default();
        write("/var/log/kosmos/plan.json", plan + "\n", 0o600)?;
        Run::new(self.log, "finish.sync", "sync").go()
    }
}

/// Everything below `dir`, relative to it.
pub fn tree(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut open = vec![dir.to_owned()];
    while let Some(d) = open.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                open.push(e.path());
            } else if let Ok(p) = e.path().strip_prefix(dir) {
                out.push(p.to_owned());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_of_the_tools() {
        assert_eq!(percent("42"), Some(0.42));
        assert_eq!(percent("[====  ] 10/20 50%"), Some(0.5));
        assert_eq!(percent("created 1234 files"), None);
        assert_eq!(
            apt_status("pmstatus:orbit-shell:42.5:Installing orbit-shell (amd64)"),
            Some((0.425, "orbit-shell"))
        );
        assert_eq!(apt_status("Setting up orbit-shell"), None);
    }
}

#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Install from the finished ISO in virtual machines and start the result.

  install_test.py ISO [case ...]     without a case: all of them

A case installs unattended through `kosmosd --apply`, starts the new system
from its own disks and looks at it over SSH. Mirrors start once more with
the first disk missing, get an empty one in its place and then start from
that one alone.
"""

from __future__ import annotations

import base64
import json
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vm  # noqa: E402

WORK = os.environ.get("KOSMOS_TEST", "tests/work")
PORT = int(os.environ.get("KOSMOS_TEST_PORT", "22722"))
PASSWORD = "Kosmos-Test-1"
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "manifests", "release")) as _f:
    RELEASE = next(line.strip() for line in _f if line.strip() and not line.startswith("#"))

CASES = {
    # name: (uefi, secure boot, disks, profile, storage, extras)
    "ext4-uefi": (True, True, 1, "server", {"filesystem": "ext4"}, {}),
    "ext4-bios": (False, False, 1, "server", {"filesystem": "ext4"}, {"swap": {"kind": "file", "mib": 512}}),
    "btrfs-uefi": (True, False, 1, "server", {"filesystem": "btrfs"}, {}),
    "luks-uefi": (True, True, 1, "server", {"filesystem": "ext4", "encrypt": True}, {}),
    "zfs-uefi": (True, False, 2, "server", {"filesystem": "zfs", "raid": "mirror"}, {}),
    "zfs-bios": (False, False, 2, "server", {"filesystem": "zfs", "raid": "mirror"}, {}),
    "zfs-crypt": (True, False, 2, "server", {"filesystem": "zfs", "raid": "mirror", "encrypt": True}, {}),
    "zfs-raid10": (True, False, 4, "server", {"filesystem": "zfs", "raid": "raid10"}, {}),
    "zfs-raidz1": (False, False, 3, "server", {"filesystem": "zfs", "raid": "raidz1"}, {}),
    "beside": (True, True, 1, "server", {"filesystem": "ext4"}, {}),
    "manual": (True, False, 1, "server", {"filesystem": "ext4"}, {}),
    "old-raid": (True, False, 1, "server", {"filesystem": "ext4"}, {}),
    "desktop": (True, False, 2, "desktop", {"filesystem": "zfs", "raid": "mirror"},
                {"browsers": ["firefox", "chromium"], "apps": ["office", "mail", "media", "images", "printing",
                                                                         "neo", "starsync", "tools"]}),
}


def extract(iso: str) -> tuple[str, str]:
    out = []
    for n in ("vmlinuz", "initrd"):
        p = os.path.join(WORK, n)
        if os.path.exists(p):
            os.remove(p)
        subprocess.run([vm.find("xorriso"), "-osirrox", "on", "-indev", iso, "-extract", f"/live/{n}", p],
                       check=True, capture_output=True)
        os.chmod(p, 0o600)
        out.append(p)
    return out[0], out[1]


class Remote:
    def __init__(self, key: str):
        self.base = ["ssh", "-i", key, "-p", str(PORT), "-o", "StrictHostKeyChecking=no", "-o", "LogLevel=ERROR",
                     "-o", "UserKnownHostsFile=/dev/null", "-o", "ConnectTimeout=3", "-o", "BatchMode=yes", "-o", "SendEnv=-*",
                     "pinkstar@127.0.0.1"]

    def run(self, cmd: str, timeout: float = 60) -> tuple[int, str]:
        try:
            r = subprocess.run([*self.base, cmd], capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return 255, "timeout"
        return r.returncode, (r.stdout + r.stderr).strip()

    def wait(self, m: vm.VM, timeout: float, shot: str) -> None:
        end = time.time() + timeout
        while time.time() < end:
            if m.proc.poll() is not None:
                raise RuntimeError("the machine went off")
            if self.run("true", 6)[0] == 0:
                return
            time.sleep(1)
        m.screenshot(shot)
        raise TimeoutError(f"no SSH, see {shot}")


def plan(case: str, key: str) -> dict:
    uefi, _, n, profile, storage, extra = CASES[case]
    desktop = profile == "desktop"
    p = {
        "version": 1, "language": "de", "locale": "de_DE.UTF-8", "keyboard": {"layout": "de", "variant": ""},
        "timezone": "Europe/Berlin", "hostname": case, "profile": profile,
        "storage": {"target": {"kind": "whole-disks", "disks": [{"path": f"/dev/vd{'abcd'[i]}"} for i in range(n)]},
                    **storage},
        "account": {"full_name": "Pink Star", "username": "pinkstar"},
        "ssh": {"server": True, "passwords": False, "keys": [key]},
        "components": ["orbit", "daybreak", "pinkpkg", "sputnik", "zenit", "sanctuary", "mzed"] if desktop
        else ["pinkpkg", "sputnik"],
        "auto_updates": True,
    }
    p.update(extra)
    if case == "beside":
        p["storage"]["target"] = {"kind": "free-space", "disk": {"path": "/dev/vda"}}
    if case == "manual":
        p["storage"]["target"] = {"kind": "manual", "mounts": [
            {"partition": "/dev/vda1", "point": "/boot/efi", "format": False},
            {"partition": "/dev/vda2", "point": "/", "format": True},
            {"partition": "/dev/vda3", "point": "/home", "format": False}]}
    return p


LIVE = "boot=live noeject kosmos.ui=none systemd.debug_shell=ttyS0 console=ttyS0 loglevel=4"


def old_raid(iso: str, kernel: tuple[str, str], disks: list[str], varsfile: str) -> None:
    """Leave a software RAID of an earlier system on the disk and switch off.

    The medium has to be started again for the installation: an array it
    puts together on its way up makes the disk count as in use.
    """
    m = vm.VM(disks, iso=iso, uefi=True, vars_file=varsfile, mem=2300, cpus=4, kernel=(*kernel, LIVE), net=False)
    ok = False
    try:
        m.expect(r"root@[^#]*# |# $", 120)
        m.prompt()
        m.run("systemctl is-system-running --wait", 90)
        m.run("printf 'label: gpt\\n,2G,R\\n,2G,R\\n' | sfdisk -q /dev/vda && udevadm settle && "
              "mdadm --create /dev/md77 --run --level=1 --raid-devices=2 --metadata=1.2 /dev/vda1 /dev/vda2 && "
              "mkfs.ext4 -q /dev/md77 && sync", check=True)
        m.send("systemctl poweroff\n")
        if not m.wait_off(60):
            raise RuntimeError("the medium does not power off")
        ok = True
    finally:
        m.close(keep=not ok)


def install(iso: str, kernel: tuple[str, str], case: str, disks: list[str], varsfile: str, pub: str) -> None:
    uefi, sb, *_ = CASES[case]
    if case == "old-raid":
        old_raid(iso, kernel, disks, varsfile)
    m = vm.VM(disks, iso=iso, uefi=uefi, secure_boot=sb, vars_file=varsfile if uefi else None, mem=2300, cpus=4,
              kernel=(*kernel, LIVE),
              net=False)
    ok = False
    try:
        m.expect(r"root@[^#]*# |# $", 120)
        m.prompt()
        m.run("systemctl is-system-running --wait", 90)
        for name, value in (("plan", plan(case, pub)), ("secrets", {"user": PASSWORD, "disk": PASSWORD})):
            text = base64.b64encode(json.dumps(value).encode()).decode()
            m.run(f"rm -f /run/{name}.b64")
            for i in range(0, len(text), 200):
                m.run(f"echo {text[i:i + 200]} >>/run/{name}.b64", check=True)
            m.run(f"base64 -d /run/{name}.b64 >/run/{name}.json", check=True)
        if case == "manual":
            m.run("printf 'label: gpt\\n,300M,U\\n,10G,L\\n,4G,L\\n' | sfdisk -q /dev/vda && udevadm settle && "
                  "mkfs.vfat -F 32 /dev/vda1 >/dev/null && mkfs.ext4 -q -L Daten /dev/vda3 && "
                  "mount /dev/vda3 /mnt && echo bleibt >/mnt/datei && umount /mnt", check=True)
        if case == "beside":
            # Another system with its own loader and its own data.
            m.run("printf 'label: gpt\\n,300M,U\\n,6G,L\\n' | sfdisk -q /dev/vda && udevadm settle && "
                  "mkfs.vfat -F 32 /dev/vda1 >/dev/null && mkfs.ext4 -q -L Daten /dev/vda2 && "
                  "mount /dev/vda2 /mnt && echo bleibt >/mnt/datei && umount /mnt && "
                  "mount /dev/vda1 /mnt && mkdir -p /mnt/EFI/Other && echo x >/mnt/EFI/Other/x.efi && umount /mnt", check=True)
        if case == "old-raid":
            # The medium leaves arrays alone until somebody asks for them.
            rc, out = m.run("cat /proc/mdstat")
            if "active" in out:
                raise RuntimeError("the medium started the old array:\n" + out)
        t = time.time()
        rc, out = m.run("kosmosd --apply /run/plan.json --secrets /run/secrets.json --yes", 900)
        with open(os.path.join(WORK, f"{case}.log"), "w") as f:
            f.write(out)
        if rc or "KOSMOS: OK" not in out:
            m.run("cat /run/kosmos/install.log | tail -60")
            raise RuntimeError(f"installation failed ({rc}):\n{out[-3500:]}")
        print(f"  installed in {time.time() - t:.0f} s", flush=True)
        rc, out = m.run("zpool list -H -o name 2>/dev/null; findmnt -R /run/kosmos/target")
        if "kosmos" in out or "pink" in out:
            raise RuntimeError("still in use after the installation: " + out)
        m.send("systemctl poweroff\n")
        if not m.wait_off(60):
            raise RuntimeError("the medium does not power off")
        ok = True
    finally:
        m.close(keep=not ok)


def look(r: Remote, case: str, degraded: bool) -> None:
    uefi, sb, _, profile, storage, _ = CASES[case]
    bad = []

    def want(what: str, cmd: str, *parts: str, absent: tuple[str, ...] = ()) -> None:
        rc, out = r.run(cmd)
        if any(p not in out for p in parts) or any(p in out for p in absent) or (not parts and rc):
            bad.append(f"{what}: {out[-600:]}")

    root = f"echo {PASSWORD} | sudo -S -p '' "
    want("identity", "cat /etc/os-release", "PinkStarOS")
    # The system says which release of PinkStarOS it is.
    want("release", "cat /etc/os-release", f'VERSION_ID="{RELEASE}"', f'PRETTY_NAME="PinkStarOS {RELEASE}"')
    want("no other name", "cat /etc/issue /etc/issue.net /etc/motd; run-parts /etc/update-motd.d 2>/dev/null; "
         "lsb_release -ds 2>/dev/null; hostnamectl; " + root + "grep menuentry /boot/grub/grub.cfg", "PinkStarOS",
         absent=("Debian GNU", "PinkStarOS GNU", "PinkStarOS 13"))
    want("menu entries", root + "grep -c '^menuentry .PinkStarOS.' /boot/grub/grub.cfg", "1")
    # The menu is Sputnik's, with its German texts, and stays so when it is written again.
    theme = root + "sh -c 'sputnik-grub-theme status; grep \"^ *set theme=\" /boot/grub/grub.cfg; ls /boot/grub/themes/sputnik'"
    want("boot menu", theme, "theme: installed", "/themes/sputnik/theme-de.txt", "theme-de.txt", "SHA256SUMS", absent=("MISSING",))
    want("menu language", root + "grep -c \"^ *set lang=de_DE\" /boot/grub/grub.cfg", "1")
    want("vendor", "dpkg-vendor --query Vendor; cat /etc/dpkg/origins/default; "
         "dpkg-query -W -f '${Status}\\n' pinkstaros-base", "PinkStarOS", "Parent: Debian", "installed")
    want("host name", "hostname", case)
    want("locale", "cat /etc/locale.conf /etc/default/locale /etc/timezone; date +%Z; cat /proc/cmdline",
         "LANG=de_DE.UTF-8\nLANG=de_DE.UTF-8", "Europe/Berlin", "CET", "sputnik.lang=de")
    want("keyboard", "cat /etc/default/keyboard", 'XKBLAYOUT="de"')
    want("failed units", "systemctl --failed --no-legend --plain", absent=(".service", ".mount"))
    want("sudo", root + "id -u", "0")
    want("root file system", "findmnt -no FSTYPE /", storage["filesystem"])
    want("package state", root + "dpkg --audit; echo end", "end", absent=("not", "nicht"))
    want("installer is gone", "command -v kosmosd; ls /run/kosmos-repo 2>/dev/null; echo end", "end", absent=("/kosmosd",))
    want("sources", "cat /etc/apt/sources.list.d/*.sources", "deb.debian.org")
    want("next kernel", root + "update-initramfs -u && echo done", "done")
    want("menu", root + "update-grub && echo done", "done")
    want("boot menu after an update", theme, "theme: installed", "/themes/sputnik/theme-de.txt", absent=("MISSING",))
    if uefi:
        want("firmware entry", root + "efibootmgr", "PinkStarOS")
    if sb:
        want("Secure Boot", "mokutil --sb-state", "enabled")
    if storage.get("encrypt") and storage["filesystem"] != "zfs":
        want("LUKS", "lsblk -no TYPE", "crypt")
    if storage["filesystem"] == "zfs":
        state = "DEGRADED" if degraded else "ONLINE"
        want("pools", root + "zpool list -H -o name,health", f"pinkstar\t{state}", f"pinkboot\t{state}")
        want("layout", root + "zpool status pinkstar",
             *{"raid10": ("mirror-0", "mirror-1"), "raidz1": ("raidz1-0",)}.get(storage["raid"], ("mirror-0",)))
        want("data sets", "zfs list -H -o name,mounted", "pinkstar/ROOT/pinkstaros\tyes", "pinkstar/home\tyes")
        want("module", root + "dkms status", "installed")
        if storage.get("encrypt"):
            want("encryption", "zfs get -H -o value encryption pinkstar", "aes-256-gcm")
    if case == "beside":
        want("the other system", root + "sh -c 'mount /dev/disk/by-label/Daten /mnt && cat /mnt/datei; umount /mnt; "
             "find /boot/efi -name x.efi'", "bleibt", "Other/x.efi")
    if case == "manual":
        want("the old /home", "cat /home/datei; findmnt -no SOURCE,LABEL /home", "bleibt", "Daten")
    if profile == "desktop":
        want("login screen", "systemctl is-active orbit-greeterd.service", "active")
        want("browsers", "command -v firefox-esr chromium", "firefox-esr", "chromium")
        want("programs", "command -v libreoffice thunderbird vlc gimp", "libreoffice", "thunderbird", "vlc", "gimp")
    else:
        want("no desktop", "dpkg -l | grep -c '^ii  orbit-' ; echo end", "0")
    # Every text with a name in it, to read after the run.
    with open(os.path.join(WORK, f"{case}-names.txt"), "w") as f:
        for cmd in ("cat /etc/os-release", "cat /etc/issue", "cat /etc/issue.net", "cat /etc/motd",
                    "cat /etc/dpkg/origins/default", "hostnamectl", "uname -v", "cat /etc/debian_version",
                    root + "grep -oE \"^\\s*(menuentry|submenu) '[^']*'\" /boot/grub/grub.cfg", root + "efibootmgr",
                    root + "grep -rIl 'Debian GNU/Linux' /etc /usr/lib/os-release /usr/share/base-files "
                    "/usr/share/applications /usr/share/desktop-base",
                    "dpkg-query -W -f '${Package} ${Version}\\n' desktop-base reportbug popularity-contest"):
            f.write(f"$ {cmd.replace(root, '')}\n{r.run(cmd)[1]}\n\n")
    if bad:
        raise RuntimeError("\n    ".join(["not as it should be"] + bad))


def start(case: str, disks: list[str], varsfile: str, r: Remote, tag: str, degraded=False) -> None:
    uefi, sb, _, profile, storage, _ = CASES[case]
    shot = os.path.abspath(os.path.join(WORK, f"{case}-{tag}.png"))
    m = vm.VM(disks, uefi=uefi, secure_boot=sb, vars_file=varsfile if uefi else None,
              mem=2300 if profile == "desktop" else 1500, cpus=4, ssh_port=PORT)
    ok = False
    t = time.time()
    try:
        if storage.get("encrypt"):
            unlock(m, r, shot)
        r.wait(m, 150, shot)
        print(f"  {tag}: up after {time.time() - t:.0f} s", flush=True)
        if profile == "desktop":
            time.sleep(8)
        r.run("systemctl is-system-running --wait", 90)
        m.screenshot(shot)
        look(r, case, degraded)
        r.run(f"echo {PASSWORD} | sudo -S systemctl poweroff")
        if not m.wait_off(90):
            raise RuntimeError("does not power off")
        ok = True
    finally:
        m.close(keep=not ok)


REPLACE = """
set -eu
old=/dev/vda new=/dev/vdb
sfdisk --dump $old | sed -E '/^(label-id|device|last-lba)/d; s/, uuid=[^,]*//' | sfdisk --quiet --wipe always $new
udevadm settle
id=$(ls /dev/disk/by-id/virtio-* | grep -v part | while read d; do [ "$(readlink -f $d)" != $new ] || echo $d; done | head -1)
for p in pinkboot:3 pinkstar:4; do
  pool=${p%:*} part=${p#*:}
  gone=$(zpool status $pool | awk '/UNAVAIL|REMOVED|FAULTED|OFFLINE/ { print $1; exit }')
  zpool replace -f $pool $gone $id-part$part
  zpool wait -t replace,resilver $pool
done
mkfs.vfat -F 32 -n EFI ${new}2 >/dev/null
udevadm settle
u=$(blkid -s UUID -o value ${new}2); k=$(blkid -s UUID -o value ${old}2)
printf '%s\n' $k $u >/etc/pinkstaros/esp.list
if [ -d /sys/firmware/efi ]; then
  pinkstaros-esp-sync --all
  efibootmgr --quiet --create --disk $new --part 2 --label 'PinkStarOS (2)' --loader '\\EFI\\pinkstaros\\grubx64.efi'
else ZPOOL_VDEV_NAME_PATH=1 grub-install $new; fi
ZPOOL_VDEV_NAME_PATH=1 update-grub
zpool status
"""


def replace(case: str, disks: list[str], varsfile: str, r: Remote) -> None:
    """docs/zfs.md, step by step: the second disk of `disks` is empty."""
    uefi, sb, *_ = CASES[case]
    shot = os.path.abspath(os.path.join(WORK, f"{case}-replace.png"))
    m = vm.VM(disks, uefi=uefi, secure_boot=sb, vars_file=varsfile if uefi else None, mem=1500, cpus=4, ssh_port=PORT)
    ok = False
    try:
        if CASES[case][4].get("encrypt"):
            unlock(m, r, shot)
        r.wait(m, 150, shot)
        code = base64.b64encode(REPLACE.encode()).decode()
        rc, out = r.run(f"echo {code} | base64 -d >/tmp/r; echo {PASSWORD} | sudo -S -p '' bash /tmp/r", 200)
        if rc or "DEGRADED" in out or out.count("state: ONLINE") != 2:
            raise RuntimeError(f"replacing the disk failed ({rc}):\n{out[-3000:]}")
        r.run(f"echo {PASSWORD} | sudo -S systemctl poweroff")
        if not m.wait_off(90):
            raise RuntimeError("does not power off")
        print("  replaced", flush=True)
        ok = True
    finally:
        m.close(keep=not ok)


def unlock(m: vm.VM, r: Remote, shot: str) -> None:
    """Types the passphrase on the screen, with the German layout in mind."""
    keys = {"-": "slash", **{c: c for c in "abcdefghijklmnopqrstuvwx1234567890"}}
    # Not into the boot menu, which would take the letters for commands.
    time.sleep(14)
    for _ in range(10):
        time.sleep(4)
        m.screenshot(shot)
        m.key(*[f"shift-{c.lower()}" if c.isupper() else keys[c] for c in PASSWORD], "ret")
        for _ in range(4):
            if r.run("true", 5)[0] == 0:
                return
            time.sleep(1)


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    os.makedirs(WORK, exist_ok=True)
    iso = vm.regular(os.path.abspath(sys.argv[1]))
    key = os.path.join(WORK, "key")
    if not os.path.exists(key):
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", key], check=True)
    pub = open(key + ".pub").read().strip()
    kernel = extract(iso)
    r = Remote(key)
    failed = []
    for case in sys.argv[2:] or list(CASES):
        print(case, flush=True)
        n = CASES[case][2]
        paths = [os.path.join(WORK, f"{case}-{i}.qcow2") for i in range(n)]
        varsfile = os.path.join(WORK, f"{case}.vars")
        for p in [*paths, varsfile, os.path.join(WORK, f"{case}-new.qcow2")]:
            if os.path.exists(p):
                os.remove(p)
        disks = [vm.new_disk(p, "24G") for p in paths]
        try:
            install(iso, kernel, case, disks, varsfile, pub)
            start(case, disks, varsfile, r, "first")
            if n > 1:
                start(case, disks[1:], varsfile, r, "one-disk", degraded=True)
                if n == 2 and case != "desktop":
                    new = vm.new_disk(os.path.join(WORK, f"{case}-new.qcow2"), "24G")
                    paths.append(new)
                    replace(case, [disks[1], new], varsfile, r)
                    # The new disk has to carry the system alone.
                    start(case, [new], varsfile, r, "new-disk", degraded=True)
            print("  ok", flush=True)
            for p in paths:
                os.remove(p)
        except (RuntimeError, TimeoutError, AssertionError) as e:
            failed.append(case)
            print(f"  FAILED: {e}", flush=True)
    print("failed: " + ", ".join(failed) if failed else "all fine")
    return bool(failed)


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Build the ISO without root on the host, inside a Debian 13 VM.

  builder.py up IMAGE    start (first time: set up) the build VM from the
                         official debian-13-nocloud-amd64.qcow2
  builder.py ssh [CMD]   shell or command in the VM
  builder.py build       copy the repository in, run iso/build.sh, fetch dist/
  builder.py down        shut the VM down; its disk with the caches stays

State lives in $KOSMOS_BUILDER (default: iso/work).
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(REPO, "tests"))
import vm  # noqa: E402

STATE = os.environ.get("KOSMOS_BUILDER", os.path.join(HERE, "work"))
PORT = int(os.environ.get("KOSMOS_BUILDER_PORT", "22622"))
KEY = os.path.join(STATE, "key")
SSH = ["-i", KEY, "-o", f"UserKnownHostsFile={STATE}/known_hosts", "-o", "StrictHostKeyChecking=accept-new",
       "-o", "LogLevel=ERROR", "-o", "ConnectTimeout=5"]
PACKAGES = ("openssh-server mmdebstrap squashfs-tools xorriso grub-pc-bin grub-efi-amd64-bin "
            "grub-efi-amd64-signed shim-signed mtools dosfstools apt-utils dpkg-dev curl gpg ca-certificates "
            "librsvg2-bin zstd uidmap python3-pil jq debian-archive-keyring fdisk")


def ssh(cmd: str, **kw) -> int:
    return subprocess.call(["ssh", *SSH, "-p", str(PORT), "root@127.0.0.1", cmd], **kw)


def up(image: str | None) -> None:
    os.makedirs(STATE, exist_ok=True)
    if os.path.exists(KEY) and ssh("true", stderr=subprocess.DEVNULL) == 0:
        return
    disk, work = os.path.join(STATE, "builder.qcow2"), os.path.join(STATE, "work.qcow2")
    fresh = not os.path.exists(disk)
    if fresh:
        if not image:
            raise SystemExit("builder: the first start needs the Debian image")
        subprocess.run(["qemu-img", "convert", "-O", "qcow2", vm.regular(image), disk + ".new"], check=True)
        subprocess.run(["qemu-img", "resize", "-q", disk + ".new", "12G"], check=True)
        vm.new_disk(work, "60G")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", KEY], check=True)
        os.replace(disk + ".new", disk)
    m = vm.VM([disk, work], uefi=False, mem=int(os.environ.get("KOSMOS_BUILDER_MEM", "2560")), cpus=os.cpu_count() or 2,
              ssh_port=PORT)
    if fresh:
        first_boot(m)
    for _ in range(90):
        if ssh("true", stderr=subprocess.DEVNULL) == 0:
            print("builder: up")
            return
        time.sleep(1)
    raise SystemExit("builder: no SSH, see " + m.log_path)


def first_boot(m: vm.VM) -> None:
    # systemd-firstboot asks for keymap, locale and a root password.
    end, quiet, size, asked = time.time() + 400, time.time(), 0, 0
    while not re.search(rb"login: *$", m.buf[-40:]):
        if time.time() > end:
            raise SystemExit("builder: no login prompt")
        m._pump(0.5)
        if len(m.buf) != size:
            size, quiet = len(m.buf), time.time()
        if re.search(rb"root password[^\n]*: ", m.buf[asked:]):
            asked = len(m.buf)
            m.send("kosmos-build\r")
        elif time.time() - quiet > 12:
            m.send("\r")
            quiet = time.time()
    m.buf = b""
    m.send("root\n")
    if m.expect(r"(Password: |root@[^#]*# )", 60).group(1) == b"Password: ":
        m.send("kosmos-build\n")
        m.expect(r"root@[^#]*# ", 60)
    m.prompt()
    pub = open(KEY + ".pub").read().strip()
    m.run("mkfs.ext4 -q -L work /dev/vdb && mkdir -p /work && echo 'LABEL=work /work ext4 defaults 0 2' >> /etc/fstab"
          " && systemctl daemon-reload && mount /work", 60, check=True)
    m.run(f"mkdir -p -m 700 /root/.ssh && echo '{pub}' > /root/.ssh/authorized_keys", check=True)
    m.run(f"export DEBIAN_FRONTEND=noninteractive; apt-get update -q >/dev/null && "
          f"apt-get install -qy --no-install-recommends {PACKAGES} >/work/apt.log 2>&1", 600, check=True)
    # The image grows its root file system on its own only with cloud-init,
    # and it comes without sfdisk, so this has to wait for the packages.
    m.run("sfdisk -N1 --force /dev/vda <<< ', +' ; partx -u /dev/vda; resize2fs /dev/vda1", 60, check=True)


def build(args: list[str]) -> None:
    keep = "find /work/src -mindepth 1 -delete 2>/dev/null; mkdir -p /work/src && tar -xf - -C /work/src"
    src = subprocess.Popen(["tar", "-cf", "-", "-C", REPO, "--exclude=./target/debug", "--exclude=./target/release/deps",
                            "--exclude=./target/release/build", "--exclude=./target/release/.fingerprint",
                            "--exclude=./iso/work", "--exclude=./tests/work", "--exclude=./dist", "--exclude=./.git", "."], stdout=subprocess.PIPE)
    if ssh(keep, stdin=src.stdout) != 0 or src.wait() != 0:
        raise SystemExit("builder: copying the sources failed")
    if ssh(f"cd /work/src && rm -rf /work/build/out && ZSTD={int(os.environ.get('ZSTD', '19'))} WORK=/work/build iso/build.sh " + " ".join(args)) != 0:
        raise SystemExit("builder: build failed")
    out = os.path.join(REPO, "dist")
    os.makedirs(out, exist_ok=True)
    back = subprocess.Popen(["ssh", *SSH, "-p", str(PORT), "root@127.0.0.1", "tar -cf - -C /work/build/out ."],
                            stdout=subprocess.PIPE)
    subprocess.run(["tar", "-xf", "-", "-C", out], stdin=back.stdout, check=True)
    if back.wait() != 0:
        raise SystemExit("builder: fetching the result failed")


def main() -> None:
    cmd, args = (sys.argv[1] if len(sys.argv) > 1 else "help"), sys.argv[2:]
    if cmd == "up":
        up(args[0] if args else None)
    elif cmd == "ssh":
        sys.exit(ssh(" ".join(args)) if args else subprocess.call(["ssh", *SSH, "-p", str(PORT), "root@127.0.0.1"]))
    elif cmd == "build":
        up(None)
        build(args)
    elif cmd == "down":
        ssh("poweroff")
    else:
        print(__doc__)


if __name__ == "__main__":
    main()

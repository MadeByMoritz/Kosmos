# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Drive QEMU machines for the ISO build and the installation tests.

Needs no root. Only image files are ever attached: `disk()` refuses
everything that is not a regular file, so no test can reach a real drive.
Derived from tests/vm.py of Sputnik.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import socket
import stat
import subprocess
import tempfile
import threading
import time

OVMF = "/usr/share/OVMF"


def find(tool: str) -> str:
    path = shutil.which(tool) or shutil.which(tool, path="/usr/sbin:/sbin")
    if not path:
        raise SystemExit(f"vm: {tool} not found")
    return path


def regular(path: str) -> str:
    if not stat.S_ISREG(os.stat(path).st_mode):
        raise SystemExit(f"vm: {path} is not a regular file")
    return path


def serial(path: str) -> str:
    """The disk keeps its serial number wherever it is plugged in."""
    return os.path.basename(path).split(".")[0][-20:]


def new_disk(path: str, size: str) -> str:
    subprocess.run([find("qemu-img"), "create", "-q", "-f", "qcow2", path, size], check=True)
    return path


class VM:
    def __init__(self, disks=(), iso=None, uefi=True, mem=2048, cpus=2, net=True, ssh_port=0,
                 secure_boot=False, vars_file=None, video="VGA,vgamem_mb=64", usb_iso=False, snapshot=False,
                 kernel=None):
        self.work = tempfile.mkdtemp(prefix="kosmos-vm-")
        self.mon = os.path.join(self.work, "mon.sock")
        self.qmp = os.path.join(self.work, "qmp.sock")
        self.ser = os.path.join(self.work, "ser.sock")
        self.log_path = os.path.join(self.work, "serial.log")
        self.log = open(self.log_path, "wb")
        smm = ",smm=on" if secure_boot else ""
        args = [
            find("qemu-system-x86_64"), "-m", str(mem), "-smp", str(cpus), "-display", "none",
            "-machine", f"q35{smm}", "-device", video, "-device", "virtio-rng-pci",
            "-device", "qemu-xhci", "-device", "usb-tablet",
            "-monitor", f"unix:{self.mon},server,nowait",
            "-qmp", f"unix:{self.qmp},server,nowait",
            "-serial", f"unix:{self.ser},server,nowait",
        ]
        if kernel:
            linux, initrd, cmdline = kernel
            args += ["-kernel", regular(linux), "-initrd", regular(initrd), "-append", cmdline]
        boot = 1
        if iso:
            regular(iso)
            if usb_iso:
                args += ["-drive", f"file={iso},if=none,id=iso,format=raw,readonly=on",
                         "-device", f"usb-storage,drive=iso,removable=on,bootindex={boot}"]
            else:
                args += ["-drive", f"file={iso},if=none,id=iso,media=cdrom,readonly=on",
                         "-device", f"ide-cd,drive=iso,bootindex={boot}"]
            boot += 1
        for i, d in enumerate(disks):
            fmt = "raw" if d.endswith((".img", ".raw")) else "qcow2"
            snap = ",snapshot=on" if snapshot else ""
            args += ["-drive", f"file={regular(d)},if=none,id=d{i},format={fmt},discard=unmap,cache=unsafe{snap}",
                     "-device", f"virtio-blk-pci,drive=d{i},serial={serial(d)},bootindex={boot + i}"]
        if net:
            fwd = f",hostfwd=tcp:127.0.0.1:{ssh_port}-:22" if ssh_port else ""
            args += ["-netdev", f"user,id=n0{fwd}", "-device", "virtio-net-pci,netdev=n0,romfile="]
        else:
            args += ["-nic", "none"]
        if uefi:
            code = "OVMF_CODE_4M.ms.fd" if secure_boot else "OVMF_CODE_4M.fd"
            vars_ = "OVMF_VARS_4M.ms.fd" if secure_boot else "OVMF_VARS_4M.fd"
            self.vars = vars_file or os.path.join(self.work, "vars.fd")
            if not os.path.exists(self.vars):
                shutil.copyfile(os.path.join(OVMF, vars_), self.vars)
            if secure_boot:
                args += ["-global", "driver=cfi.pflash01,property=secure,value=on"]
            args += ["-drive", f"if=pflash,format=raw,readonly=on,file={os.path.join(OVMF, code)}",
                     "-drive", f"if=pflash,format=raw,file={self.vars}"]
        if os.access("/dev/kvm", os.R_OK | os.W_OK):
            args += ["-enable-kvm", "-cpu", "host"]
        self.err = os.path.join(self.work, "qemu.err")
        self.proc = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                     stderr=open(self.err, "wb"), start_new_session=True)
        self.sock = self._connect(self.ser)
        self.buf = b""
        self._incoming: list[bytes] = []
        self._cond = threading.Condition()
        self._closed = False
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        # An unread serial console would block the guest.
        while not self._closed:
            try:
                d = self.sock.recv(65536)
            except OSError:
                break
            if not d:
                break
            self.log.write(d)
            self.log.flush()
            with self._cond:
                self._incoming.append(d)
                self._cond.notify_all()

    def _connect(self, path: str) -> socket.socket:
        for _ in range(200):
            try:
                s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                s.connect(path)
                return s
            except OSError:
                time.sleep(0.05)
        raise RuntimeError("QEMU did not start: " + open(self.err, errors="replace").read()[-800:])

    def _pump(self, timeout: float) -> None:
        with self._cond:
            if not self._incoming:
                self._cond.wait(timeout)
            data, self._incoming = b"".join(self._incoming), []
        self.buf += data

    def expect(self, pattern: str, timeout: float = 120.0) -> re.Match:
        pat = re.compile(pattern.encode())
        end = time.time() + timeout
        while time.time() < end:
            m = pat.search(self.buf)
            if m:
                self.buf = self.buf[m.end():]
                return m
            if self.proc.poll() is not None:
                raise RuntimeError("QEMU exited")
            self._pump(0.5)
        raise TimeoutError(f"waiting for {pattern!r}; last output:\n" + self.buf[-1500:].decode(errors="replace"))

    def send(self, text: str) -> None:
        self.sock.sendall(text.encode())

    def prompt(self) -> None:
        """Turn a fresh root shell into one `run` understands."""
        self.send("export PS1='KOSMOS-PROMPT# ' TERM=dumb; stty -echo cols 200\n")
        self.expect(r"KOSMOS-PROMPT# ", 30)
        self.run("true")

    def run(self, cmd: str, timeout: float = 120.0, check: bool = False) -> tuple[int, str]:
        self.buf = b""
        self.send(f"{cmd}; echo \"KOSMOS-RC=$?\"\n")
        m = self.expect(r"KOSMOS-RC=(\d+)\r?\n", timeout)
        out = m.string[: m.start()].decode(errors="replace").replace("\r", "")
        self.expect(r"KOSMOS-PROMPT# ", 30)
        rc = int(m.group(1))
        if check and rc:
            raise RuntimeError(f"{cmd!r} failed ({rc}): {out[-1500:]}")
        return rc, out

    def monitor(self, command: str) -> None:
        s = self._connect(self.mon)
        s.settimeout(5)
        s.recv(4096)
        s.sendall((command + "\n").encode())
        time.sleep(0.1)
        try:
            s.recv(65536)
        except socket.timeout:
            pass
        s.close()

    def screenshot(self, path: str) -> None:
        self.monitor(f"screendump {path} -f png")
        for _ in range(50):
            if os.path.exists(path) and os.path.getsize(path):
                break
            time.sleep(0.1)
        time.sleep(0.2)

    def key(self, *names: str) -> None:
        for n in names:
            self.monitor(f"sendkey {n}")

    def click(self, x: float, y: float, w: int = 1280, h: int = 800) -> None:
        """A left click at a point of a screen of w times h."""
        s = self._connect(self.qmp)
        s.settimeout(5)
        f = s.makefile("rw")
        f.readline()

        def tell(**command) -> None:
            f.write(json.dumps(command) + "\n")
            f.flush()
            while "return" not in json.loads(f.readline()):
                pass

        def button(down: bool) -> dict:
            return {"type": "btn", "data": {"button": "left", "down": down}}

        tell(execute="qmp_capabilities")
        tell(execute="input-send-event", arguments={"events": [
            {"type": "abs", "data": {"axis": a, "value": int(v * 32767 / m)}} for a, v, m in (("x", x, w), ("y", y, h))]})
        time.sleep(0.1)
        for down in (True, False):
            tell(execute="input-send-event", arguments={"events": [button(down)]})
            time.sleep(0.05)
        s.close()

    def wait_off(self, timeout: float = 120.0) -> bool:
        try:
            self.proc.wait(timeout)
            return True
        except subprocess.TimeoutExpired:
            return False

    def close(self, keep: bool = False) -> None:
        self._closed = True
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        self.log.close()
        if not keep:
            shutil.rmtree(self.work, ignore_errors=True)

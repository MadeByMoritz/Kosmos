#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
# Build pinkstaros-base and kosmos.
#   packaging/build.sh OUT BIN    BIN holds the release binaries
set -eu
cd "$(dirname "$0")/.."
out=${1:-dist} bin=${2:-target/release}
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
mkdir -p "$out"
root=$(mktemp -d)

control() { # directory depends description
	mkdir -p "$1/DEBIAN"
	cat >"$1/DEBIAN/control" <<-CONTROL
		Package: $(basename "$1")
		Version: $version
		Architecture: amd64
		Maintainer: MadeByMoritz <MadeByMoritz@users.noreply.github.com>
		Section: admin
		Priority: optional
		Depends: $2
		Homepage: https://github.com/MadeByMoritz/Kosmos
		Description: $3
	CONTROL
	install -Dm644 LICENSE "$1/usr/share/doc/$(basename "$1")/copyright"
}
pack() {
	chmod 755 "$1"
	dpkg-deb --root-owner-group -Zxz --build "$1" "$out/$(basename "$1")_${version}_amd64.deb" >/dev/null
}

p=$root/pinkstaros-base s=packaging/pinkstaros-base
control "$p" "base-files, dpkg, libc6 (>= 2.41), libgcc-s1, mount, util-linux" \
	"identity and basic settings of PinkStarOS"
install -m755 $s/preinst $s/postinst $s/postrm "$p/DEBIAN/"
install -Dm644 $s/os-release "$p/usr/lib/os-release"
install -Dm644 $s/motd "$p/usr/share/pinkstaros/motd"
install -Dm644 $s/origin "$p/etc/dpkg/origins/pinkstaros"
install -Dm644 $s/grub.cfg "$p/etc/default/grub.d/pinkstaros.cfg"
install -Dm755 $s/10_pinkstaros "$p/etc/grub.d/10_pinkstaros"
install -Dm644 $s/80pinkstaros-esp "$p/etc/apt/apt.conf.d/80pinkstaros-esp"
printf '%s\n' /etc/grub.d/10_pinkstaros /etc/dpkg/origins/pinkstaros /etc/default/grub.d/pinkstaros.cfg /etc/apt/apt.conf.d/80pinkstaros-esp >"$p/DEBIAN/conffiles"
install -Dm755 "$bin/pinkstaros-esp-sync" "$p/usr/sbin/pinkstaros-esp-sync"
install -Dm644 $s/pinkstaros-esp-sync.8 "$p/usr/share/man/man8/pinkstaros-esp-sync.8"
gzip -9n "$p/usr/share/man/man8/pinkstaros-esp-sync.8"
pack "$p"

p=$root/kosmos
control "$p" "libc6 (>= 2.41), libgcc-s1, util-linux, fdisk, dosfstools, e2fsprogs, squashfs-tools, iproute2, console-setup" \
	"installer of PinkStarOS"
sed -i '/^Homepage/i Recommends: orbit-compositor, orbit-fonts, zfsutils-linux, cryptsetup-bin, btrfs-progs, efibootmgr, network-manager' "$p/DEBIAN/control"
install -Dm755 "$bin/kosmosd" "$p/usr/sbin/kosmosd"
install -Dm755 "$bin/kosmos-tui" "$p/usr/bin/kosmos-tui"
install -Dm755 "$bin/kosmos-gui" "$p/usr/bin/kosmos-gui"
install -Dm644 packaging/third-party-licences.txt "$p/usr/share/doc/kosmos/third-party-licences.txt"
gzip -9n "$p/usr/share/doc/kosmos/third-party-licences.txt"
pack "$p"
ls -l "$out"/pinkstaros-base_* "$out"/kosmos_*
# The packages are done; what is left is a copy in the temporary directory.
find "${root:?}" -mindepth 1 -delete && rmdir "${root:?}"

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

control() { # directory depends description long-description
	name=$(basename "$1")
	doc=$1/usr/share/doc/$name
	mkdir -p "$1/DEBIAN"
	cat >"$1/DEBIAN/control" <<-CONTROL
		Package: $name
		Version: $version
		Architecture: amd64
		Maintainer: MadeByMoritz <MadeByMoritz@users.noreply.github.com>
		Section: admin
		Priority: optional
		Depends: $2
		Homepage: https://github.com/MadeByMoritz/Kosmos
		Description: $3
		$4
	CONTROL
	install -Dm644 LICENSE "$doc/copyright"
	printf '%s (%s) stable; urgency=medium\n\n  * Release %s, see https://github.com/MadeByMoritz/Kosmos/releases\n\n -- MadeByMoritz <MadeByMoritz@users.noreply.github.com>  %s\n' \
		"$name" "$version" "$version" "$(date -R -u -d "@${SOURCE_DATE_EPOCH:-$(date +%s)}")" |
		gzip -9n >"$doc/changelog.gz"
}
pack() {
	chmod 755 "$1"
	dpkg-deb --root-owner-group -Zxz --build "$1" "$out/$(basename "$1")_${version}_amd64.deb" >/dev/null
}

p=$root/pinkstaros-base s=packaging/pinkstaros-base
control "$p" "libc6 (>= 2.41), libgcc-s1, mount" \
	"identity and basic settings of PinkStarOS" \
	" The name of the system in os-release, in the greeting and in the boot
 menu, PinkStarOS as vendor for dpkg, and pinkstaros-esp-sync, which keeps
 the EFI system partitions of a mirror alike."
install -m755 $s/preinst $s/postinst $s/postrm "$p/DEBIAN/"
# The version of PinkStarOS, not the one of this package: the system says
# which release it is, in "About" and to every program that asks.
release=$(grep -v '^#' manifests/release | head -n 1)
install -d "$p/usr/lib"
sed "s/@RELEASE@/$release/g" $s/os-release >"$p/usr/lib/os-release"
chmod 644 "$p/usr/lib/os-release"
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
control "$p" "libc6 (>= 2.41), libgcc-s1, fdisk, dosfstools, e2fsprogs, squashfs-tools, iproute2, console-setup" \
	"installer of PinkStarOS" \
	" Kosmos installs PinkStarOS from its medium: a graphical and a text
 interface without root rights, and the service that carries out the
 confirmed plan. It is meant for the installation medium only."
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

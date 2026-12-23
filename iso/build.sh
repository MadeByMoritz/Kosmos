#!/bin/bash
# SPDX-License-Identifier: LicenseRef-MOL-1.0
# Build the installation medium. Needs root and a Debian 13, which
# iso/builder.py provides as a virtual machine.
#
#   WORK=/work/build iso/build.sh [stage ...]
#
# Every stage leaves a stamp with a digest of its inputs behind and is
# skipped while those stay the same.
set -euo pipefail
export LC_ALL=C.UTF-8 DEBIAN_FRONTEND=noninteractive
cd "$(dirname "$0")/.."
SRC=$PWD WORK=${WORK:-$PWD/iso/work} SUITE=trixie
stages=("$@")
[ ${#stages[@]} -gt 0 ] || stages=(components base packages pool zfs live try image)
[ "$(id -u)" = 0 ] || { echo "build.sh: needs root" >&2; exit 1; }
mkdir -p "$WORK"/{stamps,out,log}
MIRROR=${MIRROR:-http://deb.debian.org/debian}
SECURITY=${SECURITY:-http://deb.debian.org/debian-security}
AREAS="main contrib non-free non-free-firmware"
list() { sed 's/#.*//' "$1" | xargs; }

mounts=()
at_exit() {
	set +e
	for ((i = ${#mounts[@]} - 1; i >= 0; i--)); do umount -R "${mounts[i]}" 2>/dev/null || umount -l "${mounts[i]}"; done
}
trap at_exit EXIT
bind() { mkdir -p "${@: -1}"; mount "$@"; mounts+=("${@: -1}"); }
drop() { umount -R "$1"; for i in "${!mounts[@]}"; do [ "${mounts[i]}" != "$1" ] || unset "mounts[i]"; done; mounts=("${mounts[@]}"); }

# layer NAME LOWER...: a writable view at $WORK/mnt/NAME; changes land in
# $WORK/layers/NAME. The first lower directory is on top.
layer() {
	local n=$1 m=$WORK/mnt/$1; shift
	rm -rf "$WORK/layers/$n" "$WORK/ovl/$n"
	mkdir -p "$WORK/layers/$n" "$WORK/ovl/$n" "$m"
	bind -t overlay overlay -o "lowerdir=$(IFS=:; echo "$*"),upperdir=$WORK/layers/$n,workdir=$WORK/ovl/$n" "$m"
	ROOT=$m
}
enter_mounts() {
	bind -t proc proc "$ROOT/proc"
	bind -t sysfs sysfs "$ROOT/sys"
	bind --rbind /dev "$ROOT/dev"; mount --make-rslave "$ROOT/dev"
	bind -t tmpfs tmpfs "$ROOT/run"
	bind --bind "$WORK/repo" "$ROOT/run/kosmos-repo"
	bind --bind "$WORK/archives" "$ROOT/run/kosmos-archives"
	printf '#!/bin/sh\nexit 101\n' >"$ROOT/run/policy-rc.d"; chmod +x "$ROOT/run/policy-rc.d"
	ln -sfn /run/policy-rc.d "$ROOT/usr/sbin/policy-rc.d"
	mkdir -p "$ROOT/run/kosmos-lists/partial"
	cp -r "$WORK/lists/." "$ROOT/run/kosmos-lists/"
	sources /run/kosmos-repo >"$ROOT/run/kosmos.list"
	cp /etc/resolv.conf "$ROOT/run/resolv.conf"
}
leave_mounts() {
	rm -f "$ROOT/usr/sbin/policy-rc.d"
	drop "$ROOT/run/kosmos-archives"; drop "$ROOT/run/kosmos-repo"
	drop "$ROOT/run"; drop "$ROOT/dev"; drop "$ROOT/sys"; drop "$ROOT/proc"
}
sources() {
	echo "deb [trusted=yes] file:$1 ./"
	echo "deb [signed-by=/usr/share/keyrings/debian-archive-keyring.gpg] $MIRROR $SUITE $AREAS"
	echo "deb [signed-by=/usr/share/keyrings/debian-archive-keyring.gpg] $MIRROR $SUITE-updates $AREAS"
	echo "deb [signed-by=/usr/share/keyrings/debian-archive-keyring.gpg] $SECURITY $SUITE-security $AREAS"
}
# apt inside $ROOT that leaves no lists or archives behind.
apt_in() {
	chroot "$ROOT" apt-get -qy -o Dir::Etc::sourcelist=/run/kosmos.list -o Dir::Etc::sourceparts=/dev/null \
		-o Dir::State::lists=/run/kosmos-lists -o Dir::Cache::archives="${ARCHIVES:-/run/kosmos-archives}" \
		-o Dir::Cache::pkgcache= -o Dir::Cache::srcpkgcache= -o APT::Sandbox::User=root \
		-o APT::Keep-Downloaded-Packages=true -o Dpkg::Use-Pty=0 -o Acquire::Languages=none "$@"
}
index() { (cd "$1" && apt-ftparchive packages . >Packages && gzip -9nk -f Packages && apt-ftparchive release . >Release); }
clean_root() {
	rm -rf "$1"/var/cache/apt/*.bin "$1"/var/lib/apt/lists/* "$1"/var/log/{apt,dpkg.log,alternatives.log,bootstrap.log} \
		"$1"/var/cache/debconf/*-old "$1"/var/lib/dpkg/*-old "$1"/tmp/* "$1"/var/tmp/* "$1"/etc/apt/apt.conf.d/99mmdebootstrap
	: >"$1/etc/machine-id"; rm -f "$1/var/lib/dbus/machine-id"
}

stage_components() { # downloads, checked against manifests/components.tsv
	mkdir -p "$WORK/repo"
	local f sum url
	grep -v '^#' manifests/components.tsv >"$WORK/components.want"
	while IFS=$'\t' read -r f sum url; do
		echo "$sum  $WORK/repo/$f" | sha256sum -c --status 2>/dev/null && continue
		curl -fsSL --retry 3 -o "$WORK/repo/$f.part" "$url"
		echo "$sum  $WORK/repo/$f.part" | sha256sum -c --quiet
		mv "$WORK/repo/$f.part" "$WORK/repo/$f"
	done <"$WORK/components.want"
	for f in "$WORK"/repo/*.deb; do
		cut -f1 "$WORK/components.want" | grep -qxF "$(basename "$f")" || rm -f "$f"
	done
	index "$WORK/repo"
}

stage_base() { # plain Debian
	local inc exc
	inc=$(list manifests/base.list | tr ' ' ,)
	rm -rf "$WORK/debian" "$WORK/lists"; mkdir -p "$WORK/archives/partial"
	mmdebstrap --mode=root --variant=important --components="${AREAS// /,}" --include="$inc" \
		--aptopt='Acquire::Languages "none"' --aptopt='APT::Install-Recommends "false"' \
		--setup-hook='mkdir -p "$1/var/cache/apt/archives" && cp -n '"$WORK"'/archives/*.deb "$1/var/cache/apt/archives/" 2>/dev/null || :' \
		--customize-hook='cp -n "$1"/var/cache/apt/archives/*.deb '"$WORK"'/archives/ 2>/dev/null || :' \
		--skip=essential/unlink,cleanup/apt,download/empty \
		"$SUITE" "$WORK/debian" \
		"deb $MIRROR $SUITE $AREAS" "deb $MIRROR $SUITE-updates $AREAS" "deb $SECURITY $SUITE-security $AREAS"
	exc=$(for p in $(list manifests/base-exclude.list); do
		chroot "$WORK/debian" dpkg-query -W -f '${db:Status-Status} ${Package}\n' "$p" 2>/dev/null | sed -n 's/^installed //p'; done)
	[ -z "$exc" ] || chroot "$WORK/debian" apt-get -qy --autoremove purge $exc
	cp -a "$WORK/debian/var/lib/apt/lists" "$WORK/lists"; rm -rf "$WORK/lists/partial"
	rm -f "$WORK"/debian/var/cache/apt/archives/*.deb
	clean_root "$WORK/debian"
	du -sh "$WORK/debian"
}

stage_packages() { # PinkStarOS' own packages: identity of the system, the installer
	packaging/build.sh "$WORK/repo" target/release
	for f in "$WORK"/repo/pinkstaros-base_*.deb "$WORK"/repo/kosmos_*.deb; do echo "$f"; done
	index "$WORK/repo"
	# The base system is Debian plus the identity package.
	layer base "$WORK/debian"
	enter_mounts
	apt_in update
	apt_in install --no-install-recommends pinkstaros-base
	leave_mounts
	clean_root "$ROOT"
	mkdir -p "$ROOT/etc/apt/sources.list.d"
	rm -f "$ROOT/etc/apt/sources.list"
	cat >"$ROOT/etc/apt/sources.list.d/debian.sources" <<-EOF
		Types: deb
		URIs: http://deb.debian.org/debian
		Suites: $SUITE $SUITE-updates
		Components: $AREAS
		Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg

		Types: deb
		URIs: http://security.debian.org/debian-security
		Suites: $SUITE-security
		Components: $AREAS
		Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg
	EOF
	mkdir -p "$WORK/tree/live"
	rm -f "$WORK/tree/live/base.squashfs"
	mksquashfs "$ROOT" "$WORK/tree/live/base.squashfs" -comp zstd -Xcompression-level "${ZSTD:-19}" -b 1M -noappend -quiet -no-progress
	ls -la "$WORK/tree/live"
}

# Dependencies of every entry of the catalog, each on top of the base system.
stage_pool() {
	local id kind rec pkgs flag opts
	rm -rf "$WORK/tree/pool"; mkdir -p "$WORK/tree/pool" "$WORK/plan"
	rm -f "$WORK"/plan/*
	layer pool "$WORK/layers/base" "$WORK/debian"
	enter_mounts
	apt_in update
	target/release/kosmosd --catalog >"$WORK/catalog.tsv"
	while IFS=$'\t' read -r id kind rec pkgs; do
		flag=--no-install-recommends
		[ "$rec" = 0 ] || flag=--install-recommends
		apt_in -s install $flag $pkgs | sed -n 's/^Inst \([^ ]*\).*/\1/p' >"$WORK/plan/$id"
		apt_in --download-only install $flag $pkgs </dev/null
		# With an empty cache apt lists every file, not only new ones.
		ARCHIVES=/run/none apt_in --print-uris install $flag $pkgs </dev/null |
			sed -n "s/^'\([^']*\)' \([^ ]*\) .*/\1\t\2/p" >"$WORK/plan/$id.files"
	done <"$WORK/catalog.tsv"
	leave_mounts
	# shellcheck disable=SC2002
	cat "$WORK"/plan/*.files | sort -u | while IFS=$'\t' read -r uri file; do
		case $uri in
		file:*) cp -n "$WORK/repo/$(basename "$uri")" "$WORK/tree/pool/" ;;
		*) cp -n "$WORK/archives/$file" "$WORK/tree/pool/" ;;
		esac
	done
	index "$WORK/tree/pool"
	du -sh "$WORK/tree/pool"
}

# The ZFS module for the kernel of the medium, built the way dkms does it on
# an installed system.
stage_zfs() {
	local k made
	k=$(ls "$WORK/debian/usr/lib/modules")
	# Building takes minutes and depends on these two versions only.
	made="$k $(cd "$WORK/tree/pool" && ls zfs-dkms_*)"
	if [ -s "$WORK/tree/kosmos/zfs-$k.tar.zst" ] && [ "$(cat "$WORK/stamps/module" 2>/dev/null)" = "$made" ]; then
		echo "$made is there"
		return
	fi
	layer zfs "$WORK/layers/base" "$WORK/debian"
	enter_mounts
	apt_in update
	apt_in install --no-install-recommends linux-headers-amd64 zfs-dkms
	chroot "$ROOT" dkms status
	chroot "$ROOT" modinfo -k "$k" -F version zfs
	leave_mounts
	mkdir -p "$WORK/tree/kosmos"
	rm -f "$WORK"/tree/kosmos/zfs-*
	# Without the key dkms made for signing: every system gets its own.
	tar -C "$ROOT" --create --zstd --numeric-owner --file "$WORK/tree/kosmos/zfs-$k.tar.zst" \
		--exclude='*/build' --exclude='*/log' var/lib/dkms/zfs "usr/lib/modules/$k/updates"
	echo "$made" >"$WORK/stamps/module"
	ls -la "$WORK/tree/kosmos"
}

# What runs from the medium: a thin layer on the base system, so that the
# installer copies the base itself without anything of the live system.
stage_live() {
	local k
	k=$(ls "$WORK/debian/usr/lib/modules")
	layer live "$WORK/layers/base" "$WORK/debian"
	enter_mounts
	# orbit-theme-cursors 1.1.7 links into this directory without making it.
	mkdir -p "$ROOT/usr/share/icons/default"
	apt_in update
	apt_in install --no-install-recommends $(list manifests/live.list)
	cp -r --no-preserve=ownership iso/live/. "$ROOT/"
	printf 'de_DE.UTF-8 UTF-8\nen_US.UTF-8 UTF-8\n' >"$ROOT/etc/locale.gen"
	chroot "$ROOT" locale-gen
	echo kosmos >"$ROOT/etc/hostname"
	printf '127.0.0.1\tlocalhost\n127.0.1.1\tkosmos\n::1\tlocalhost ip6-localhost ip6-loopback\n' >"$ROOT/etc/hosts"
	python3 -I iso/console-font.py "$ROOT/usr/share/consolefonts/Lat15-Terminus16.psf.gz" "$ROOT/usr/share/consolefonts/kosmos16.psf.gz"
	sed -i 's/^FONTFACE=.*/FONTFACE="Terminus"/; s/^FONTSIZE=.*/FONTSIZE="8x16"/; s/^CODESET=.*/CODESET="Lat15"/' "$ROOT/etc/default/console-setup"
	echo 'FONT="kosmos16.psf.gz"' >>"$ROOT/etc/default/console-setup"
	chroot "$ROOT" useradd --system --create-home --home-dir /home/kosmos --shell /bin/sh --user-group \
		--groups video,input,render kosmos
	chroot "$ROOT" systemctl enable kosmosd.service kosmos-session.service kosmos-serial.service NetworkManager.service
	# Pools and arrays of the machine stay untouched until the user decides,
	# and nothing updates a system that lives in memory.
	chroot "$ROOT" systemctl mask getty@tty1.service apt-daily.timer apt-daily-upgrade.timer man-db.timer \
		zfs-import-cache.service zfs-import-scan.service zfs-mount.service zfs-share.service zfs-zed.service \
		zfs-volume-wait.service e2scrub_all.timer fstrim.timer NetworkManager-wait-online.service
	tar -C "$ROOT" --extract --zstd --file "$WORK/tree/kosmos/zfs-$k.tar.zst" "usr/lib/modules/$k/updates"
	chroot "$ROOT" depmod "$k"
	chroot "$ROOT" modinfo -k "$k" -n zfs
	chroot "$ROOT" update-initramfs -u -k "$k"
	cp "$ROOT/boot/vmlinuz-$k" "$WORK/tree/live/vmlinuz"
	cp "$ROOT/boot/initrd.img-$k" "$WORK/tree/live/initrd"
	leave_mounts
	clean_root "$ROOT"
	drop "$ROOT"
	rm -f "$WORK/layers/live/boot/initrd.img-$k" "$WORK/tree/live/live.squashfs"
	mksquashfs "$WORK/layers/live" "$WORK/tree/live/live.squashfs" -comp zstd -Xcompression-level "${ZSTD:-19}" -b 1M -noappend -quiet -no-progress
	printf 'base.squashfs\nlive.squashfs\n' >"$WORK/tree/live/filesystem.module"
	ls -la "$WORK/tree/live"
}

# The desktop to try without installing: what Kosmos puts on a disk when
# every choice is left as offered, with a user who is signed in at once and
# with Kosmos in the start menu. A layer on the base system of its own,
# started with "module=desktop" instead of the layer of the installer.
# Only the second, larger medium carries it.
stage_try() {
	local k rec pkgs flag groups g
	k=$(ls "$WORK/debian/usr/lib/modules")
	layer try "$WORK/layers/base" "$WORK/debian"
	enter_mounts
	mkdir -p "$ROOT/usr/share/icons/default"
	apt_in update
	target/release/kosmosd --live >"$WORK/try.tsv"
	while IFS=$'\t' read -r rec pkgs; do
		flag=--no-install-recommends
		[ "$rec" = 0 ] || flag=--install-recommends
		# shellcheck disable=SC2086 # a list of packages
		apt_in install $flag $pkgs </dev/null
	done <"$WORK/try.tsv"
	# Kosmos and what it works with, as on the medium that only installs.
	apt_in install --no-install-recommends $(list manifests/live.list) </dev/null
	for f in usr/lib/systemd/system/kosmosd.service etc/lvm/lvmlocal.conf etc/mdadm/mdadm.conf; do
		install -Dm644 "iso/live/$f" "$ROOT/$f"
	done
	cp -r --no-preserve=ownership iso/try/. "$ROOT/"
	chmod 440 "$ROOT/etc/sudoers.d/pinkstaros-live"
	chmod 644 "$ROOT/etc/pinkstaros/autologin"
	printf 'de_DE.UTF-8 UTF-8\nen_US.UTF-8 UTF-8\n' >"$ROOT/etc/locale.gen"
	chroot "$ROOT" locale-gen
	echo 'LANG=de_DE.UTF-8' >"$ROOT/etc/locale.conf"
	ln -sfn ../locale.conf "$ROOT/etc/default/locale"
	sed -i 's/^XKBLAYOUT=.*/XKBLAYOUT="de"/' "$ROOT/etc/default/keyboard"
	ln -sfn /usr/share/zoneinfo/Europe/Berlin "$ROOT/etc/localtime"
	echo Europe/Berlin >"$ROOT/etc/timezone"
	echo pinkstaros >"$ROOT/etc/hostname"
	printf '127.0.0.1\tlocalhost\n127.0.1.1\tpinkstaros\n::1\tlocalhost ip6-localhost ip6-loopback\n' >"$ROOT/etc/hosts"
	# The groups Kosmos gives the first user of an installed system.
	groups=
	for g in sudo adm cdrom audio video plugdev netdev bluetooth lpadmin scanner; do
		! grep -q "^$g:" "$ROOT/etc/group" || groups=${groups:+$groups,}$g
	done
	chroot "$ROOT" useradd --create-home --shell /bin/bash --comment PinkStarOS --groups "$groups" pinkstar
	echo 'pinkstar:pinkstar' | chroot "$ROOT" chpasswd
	# Nobody is locked out of a system to try, and the screen stays on
	# while Kosmos installs from it.
	mkdir -p "$ROOT/home/pinkstar/.config/pinkstaros"
	printf 'version = 2\n\n[idle]\nlock_after_minutes = 0\nscreen_off_after_minutes = 0\n' >"$ROOT/home/pinkstar/.config/pinkstaros/desktop.toml"
	chroot "$ROOT" chown -R pinkstar:pinkstar /home/pinkstar/.config
	chroot "$ROOT" passwd --lock root
	# As Kosmos sets a desktop up.
	chroot "$ROOT" systemctl enable orbit-greeterd.service NetworkManager.service kosmosd.service pinkstaros-live.service
	chroot "$ROOT" systemctl set-default graphical.target
	# Nothing looks for updates of a system that lives in memory, and pools
	# and arrays of the machine stay untouched until the user decides.
	chroot "$ROOT" systemctl mask apt-daily.timer apt-daily-upgrade.timer man-db.timer pinkpkg-refresh.timer \
		zfs-import-cache.service zfs-import-scan.service zfs-mount.service zfs-share.service zfs-zed.service \
		zfs-volume-wait.service e2scrub_all.timer fstrim.timer NetworkManager-wait-online.service
	tar -C "$ROOT" --extract --zstd --file "$WORK/tree/kosmos/zfs-$k.tar.zst" "usr/lib/modules/$k/updates"
	chroot "$ROOT" depmod "$k"
	leave_mounts
	[ ! -e "$ROOT/usr/lib/systemd/systemd-resolved" ] || ln -sfn ../run/systemd/resolve/stub-resolv.conf "$ROOT/etc/resolv.conf"
	printf '{"installer":"Kosmos %s","profile":"desktop","live":true}\n' \
		"$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)" >"$ROOT/etc/pinkstaros/install.json"
	clean_root "$ROOT"
	drop "$ROOT"
	# The medium starts with the kernel and the initrd of the installer.
	rm -rf "$WORK/layers/try/boot" "$WORK/try"; mkdir -p "$WORK/try"
	mksquashfs "$WORK/layers/try" "$WORK/try/desktop.squashfs" -comp zstd -Xcompression-level "${ZSTD:-19}" -b 1M -noappend -quiet -no-progress
	printf 'base.squashfs\ndesktop.squashfs\n' >"$WORK/try/desktop.module"
	ls -la "$WORK/try"
}

# medium.json and the checksums the installer looks at, the boot loaders, the ISO.
stage_image() {
	local tree=$WORK/tree tmp=$WORK/img version release theme fonts f
	version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
	# The file of the medium carries the version of PinkStarOS in its name.
	release=$(list manifests/release)
	case $release in
	'' | *[!0-9A-Za-z.~+-]* | *' '*) echo "build.sh: manifests/release has no usable version: '$release'" >&2; return 1 ;;
	esac
	rm -rf "$tmp" "$tree/boot" "$tree/EFI" "$tree/.disk"; mkdir -p "$tmp" "$tree/boot/grub" "$tree/.disk" "$WORK/out"
	python3 -I - "$WORK/plan" "$tree/pool/Packages" "$version" >"$tree/kosmos/medium.json" <<-'EOF'
		import json, pathlib, sys
		plan, packages, version = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
		size, name = {}, ""
		for l in open(packages, encoding="utf-8"):
		    k, _, v = l.partition(": ")
		    if k == "Package":
		        name = v.strip()
		    elif k == "Installed-Size":
		        size[name] = int(v) * 1024
		ids = sorted(p.stem for p in plan.glob("*.files"))
		sizes = {i: sum(size.get(p, 0) for p in (plan / i).read_text().split()) for i in ids}
		json.dump({"version": version, "bundled": ids, "sizes": sizes}, sys.stdout, indent=1)
	EOF
	(cd "$tree" && find live/base.squashfs pool kosmos -type f ! -name SHA256SUMS | sort | xargs -d '\n' sha256sum >kosmos/SHA256SUMS)
	echo "PinkStarOS $release (Kosmos $version)" >"$tree/.disk/info"

	rm -rf "$WORK/sputnik"; dpkg-deb -x "$WORK"/repo/sputnik-grub_*_all.deb "$WORK/sputnik"
	theme=$WORK/sputnik/usr/share/sputnik-bootmanager/1080p
	cp -r "$theme" "$tree/boot/grub/sputnik"
	sed 's/text = ".*Enter Starten.*"/text = "Enter Starten   E Bearbeiten   C Konsole"/' "$theme/theme-de.txt" >"$tree/boot/grub/sputnik/theme-ascii.txt"
	fonts=$(cd "$theme" && echo *.pf2)
	sed "s/@VERSION@/$version/; s/@FONTS@/$fonts/" iso/boot/grub.cfg >"$tree/boot/grub/grub.cfg"

	grub-mkstandalone -d /usr/lib/grub/i386-pc -O i386-pc --fonts='' --locales='' --themes='' \
		--modules="biosdisk iso9660 part_gpt part_msdos search search_fs_file" \
		--install-modules="biosdisk normal linux iso9660 part_gpt part_msdos search search_fs_file configfile serial terminal gfxterm gfxmenu png font all_video vbe vga video echo reboot halt test" \
		-o "$tmp/bios" "boot/grub/grub.cfg=iso/boot/early.cfg"
	cat /usr/lib/grub/i386-pc/cdboot.img "$tmp/bios" >"$tree/boot/grub/bios.img"
	# Debian's signed loaders, so that the medium starts with Secure Boot.
	truncate -s 12M "$tmp/esp.img"
	mformat -i "$tmp/esp.img" -N 4b4f534d ::
	mmd -i "$tmp/esp.img" ::EFI ::EFI/BOOT ::EFI/debian ::boot ::boot/grub
	mcopy -i "$tmp/esp.img" /usr/lib/shim/shimx64.efi.signed ::EFI/BOOT/BOOTX64.EFI
	mcopy -i "$tmp/esp.img" /usr/lib/shim/mmx64.efi.signed ::EFI/BOOT/mmx64.efi
	mcopy -i "$tmp/esp.img" /usr/lib/grub/x86_64-efi-signed/gcdx64.efi.signed ::EFI/BOOT/grubx64.efi
	mcopy -i "$tmp/esp.img" iso/boot/early.cfg ::EFI/debian/grub.cfg
	mcopy -i "$tmp/esp.img" iso/boot/early.cfg ::boot/grub/grub.cfg

	# Two media from one tree: the one that installs, and the one that
	# also carries the desktop to try. The boot menu offers trying where
	# that layer is on the medium.
	medium() { # FILE [more of what xorriso puts on it]
		local f=$1; shift
		xorriso -as mkisofs -quiet -V PinkStarOS -R -J -joliet-long -o "$f" \
			--grub2-mbr /usr/lib/grub/i386-pc/boot_hybrid.img -partition_offset 16 \
			-b boot/grub/bios.img -no-emul-boot -boot-load-size 4 -boot-info-table --grub2-boot-info \
			-append_partition 2 0xef "$tmp/esp.img" -appended_part_as_gpt \
			-eltorito-alt-boot -e '--interval:appended_partition_2:all::' -no-emul-boot "$@" "$tree"
		(cd "$WORK/out" && sha256sum "$(basename "$f")" >"$(basename "$f").sha256")
	}
	rm -f "$WORK"/out/PinkStarOS-*
	medium "$WORK/out/PinkStarOS-$release-amd64.iso"
	if [ -s "$WORK/try/desktop.squashfs" ]; then
		medium "$WORK/out/PinkStarOS-$release-live-amd64.iso" -graft-points \
			"live/desktop.squashfs=$WORK/try/desktop.squashfs" "live/desktop.module=$WORK/try/desktop.module"
	fi
	ls -la "$WORK/out"
}

for s in "${stages[@]}"; do
	case $s in
	components) in=(manifests/components.tsv) ;;
	base) in=(manifests/base.list manifests/base-exclude.list) ;;
	*) in=() ;;
	esac
	want=$({ declare -f "stage_$s"; [ ${#in[@]} = 0 ] || cat "${in[@]}"; } | sha256sum)
	if [ ${#in[@]} -gt 0 ] && [ "$(cat "$WORK/stamps/$s" 2>/dev/null)" = "$want" ]; then
		echo "== $s (unchanged)"
		continue
	fi
	echo "== $s"
	t=$SECONDS
	rm -f "$WORK/stamps/$s"
	# Not "stage || ...": that would switch "set -e" off inside the stage.
	set +e
	(set -e; trap at_exit EXIT; "stage_$s") >"$WORK/log/$s.log" 2>&1
	rc=$?
	set -e
	[ $rc = 0 ] || { tail -40 "$WORK/log/$s.log"; echo "build.sh: $s failed" >&2; exit 1; }
	echo "$want" >"$WORK/stamps/$s"
	echo "   $((SECONDS - t)) s"
done

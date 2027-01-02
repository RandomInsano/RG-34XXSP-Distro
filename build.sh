#!/bin/bash
# Build the RG34XX SP SD card image on Debian/Ubuntu (arm64 or x86-64), as a normal user.
#   ./build.sh deps      install build packages (uses sudo)
#   ./build.sh           build everything -> build/out/rg34xxsp.img
#   ./build.sh STEP...   fetch unpack atf uboot busybox ext4 wifi ssh kernel image
# WORK is the folder to build in (default: build/, here). It needs a case-sensitive filesystem and a path without spaces.
set -euo pipefail
TOP=$(cd "$(dirname "$0")" && pwd)
WORK=${WORK:-$TOP/build}
DL=$WORK/dl SRC=$WORK/src OUT=$WORK/out
CROSS=${CROSS:-aarch64-linux-gnu-}
JOBS=${JOBS:-$(nproc)}
DISK_ID=34885350      # the root PARTUUID in extlinux.conf is derived from this
BOOT_MB=128 ROOT_MB=512   # both must end below 2 GiB, where the games drive starts (rg-games)
export KBUILD_BUILD_USER=build KBUILD_BUILD_HOST=rg34xxsp
# Some of the sources ask git for their version: they must not find this repository around them
export GIT_CEILING_DIRECTORIES=$SRC

check_folder() {
	case $WORK in *[[:space:]:]*)
		echo "Linux cannot be built in \"$WORK\": the path has a space or a colon. Move this folder, or set WORK to another one." >&2; exit 1 ;; esac
	mkdir -p "$DL" "$SRC" "$OUT"
	: > "$WORK/.case"
	if [ -e "$WORK/.CASE" ]; then
		rm "$WORK/.case"
		echo "Linux cannot be built in $WORK: file names there do not tell a from A. Set WORK to a folder where they do." >&2; exit 1
	fi
	rm "$WORK/.case"
}

deps() {
	local cross=(); [ "$(uname -m)" = aarch64 ] || cross=(gcc-aarch64-linux-gnu libc6-dev-arm64-cross)
	local sudo=(sudo); [ "$(id -u)" = 0 ] && sudo=()
	"${sudo[@]}" apt-get update
	"${sudo[@]}" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
		build-essential "${cross[@]}" bc bison flex \
		libssl-dev libjitterentropy3-dev pkg-config libgnutls28-dev libelf-dev swig python3-dev python3-setuptools \
		python3-pyelftools device-tree-compiler kmod cpio rsync curl ca-certificates xz-utils bzip2 \
		fakeroot mtools dosfstools e2fsprogs fdisk uuid-dev lz4
}

fetch_one() {
	local f=$DL/$1
	[ -f "$f" ] && echo "$2  $f" | sha256sum -c --quiet 2>/dev/null && return
	curl -fL --retry 3 -sS -o "$f.part" "$3"
	echo "$2  $f.part" | sha256sum -c --quiet
	mv "$f.part" "$f"
}

fetch() {
	local n s u pids=() p
	while read -r n s u; do
		[[ $n == \#* || -z $n ]] && continue
		fetch_one "$n" "$s" "$u" & pids+=($!)
	done < "$TOP/sources.txt"
	for p in "${pids[@]}"; do wait "$p"; done
}

# unpack_one DIR TARBALL [patch dir]
unpack_one() {
	[ -f "$SRC/$1/.unpacked" ] && return
	rm -rf "${SRC:?}/$1"; mkdir -p "$SRC/$1"
	tar xf "$DL/$2" -C "$SRC/$1" --strip-components=1
	if [ -n "${3:-}" ]; then
		local p
		for p in "$TOP/$3"/*.patch; do
			patch -d "$SRC/$1" -p1 -s -N --no-backup-if-mismatch < "$p" || { echo "patch failed: $p" >&2; return 1; }
		done
	fi
	touch "$SRC/$1/.unpacked"
}

unpack() {
	local pids=() p
	unpack_one linux linux-7.4.tar.xz kernel/patches & pids+=($!)
	unpack_one uboot u-boot-2026.01.tar.gz bootloader/uboot/patches & pids+=($!)
	unpack_one atf tf-a-2.12.0.tar.gz bootloader/atf/patches & pids+=($!)
	unpack_one stub suspend-stub.tar.gz & pids+=($!)
	unpack_one joypad rocknix-joypad.tar.gz & pids+=($!)
	unpack_one busybox busybox-1.38.0.tar.bz2 & pids+=($!)
	unpack_one e2fsprogs e2fsprogs-1.47.4.tar.xz & pids+=($!)
	unpack_one libnl libnl-3.12.0.tar.gz & pids+=($!)
	unpack_one wpa wpa_supplicant-2.12.2.tar.gz & pids+=($!)
	unpack_one regdb wireless-regdb-2026.09.03.tar.xz & pids+=($!)
	unpack_one dropbear dropbear-2026.95.tar.bz2 & pids+=($!)
	for p in "${pids[@]}"; do wait "$p"; done
}

# Suspend stubs -> TF-A (BL31). Waking up sets the memory up again, with a small program for each type of memory. TF-A
# holds them all and picks one. Only these programs use the defconfigs named after a memory type.
atf() {
	cp "$TOP"/bootloader/uboot/configs/*_defconfig "$SRC/uboot/configs/"
	local t
	for t in lpddr4 lpddr3; do
		mkdir -p "$SRC/stub/build-$t"
		make -C "$SRC/stub/build-$t" -f "$SRC/stub/Makefile" SRC_DIR="$SRC/stub" \
			UBOOT_DIR="$SRC/uboot" ATF_DIR="$SRC/atf" OUT="suspend_stub_$t.bin" \
			DEFCONFIG="$SRC/uboot/configs/anbernic_rg35xx_h700_${t}_defconfig" CROSS_COMPILE="$CROSS"
	done
	make -C "$SRC/atf" -j"$JOBS" CROSS_COMPILE="$CROSS" PLAT=sun50i_h616 SUNXI_SYSTEM_SUSPEND=1 \
		SUNXI_SUSPEND_STUB="$SRC/stub/suspend_stub_lpddr4.bin" \
		SUNXI_SUSPEND_STUB2="$SRC/stub/suspend_stub_lpddr3.bin" bl31
}

# U-Boot with SPL, which sets up the memory: the same for every handheld. It finds out whether the memory is LPDDR4
# (the first units; the stock boot0 runs it at 672 MHz) or LPDDR3 (those made since 2026), see patch 0004.
uboot() {
	cp "$TOP"/bootloader/uboot/configs/*_defconfig "$SRC/uboot/configs/"
	make -C "$SRC/uboot" ARCH=arm CROSS_COMPILE="$CROSS" anbernic_rg35xx_h700_defconfig
	make -C "$SRC/uboot" -j"$JOBS" ARCH=arm CROSS_COMPILE="$CROSS" SCP=/dev/null \
		BL31="$SRC/atf/build/sun50i_h616/release/bl31.bin"
	cp "$SRC/uboot/u-boot-sunxi-with-spl.bin" "$OUT/"
}

# yes(1) dies of SIGPIPE when oldconfig finishes, hence the subshell
busybox() {
	cd "$SRC/busybox"
	make -s defconfig
	local l k
	while read -r l; do
		k=$(sed -nE 's/^(# )?(CONFIG_[A-Z0-9_]+).*/\2/p' <<< "$l")
		[ -n "$k" ] || continue
		sed -i -E "/^(# )?$k(=| is not set)/d" .config
		echo "$l" >> .config
	done < "$TOP/userland/busybox/busybox.fragment"
	(set +o pipefail; yes '' | make -s oldconfig >/dev/null)
	make -s -j"$JOBS" CROSS_COMPILE="$CROSS"
	make -s CROSS_COMPILE="$CROSS" CONFIG_PREFIX="$OUT/busybox-root" install
	"${CROSS}gcc" -O2 -Wall -Wextra -static -s -o "$OUT/rgctl" "$TOP/tools/rgctl/rgctl.c" -lm
	"${CROSS}gcc" -O2 -Wall -Wextra -static -s -o "$OUT/rg-good" "$TOP/tools/rg-good/rg-good.c"
}

# What makes a games drive with ext4 (rg-games), static. BusyBox's own mke2fs and chattr only know ext2
ext4() {
	cd "$SRC/e2fsprogs"
	[ -f Makefile ] || ./configure --host=aarch64-linux-gnu --enable-libuuid --enable-libblkid --disable-nls --disable-uuidd \
		--disable-fsck --disable-debugfs --disable-imager --disable-resizer --disable-defrag --disable-fuse2fs \
		--disable-tdb --disable-e2initrd-helper --without-libarchive --without-udev-rules-dir --without-systemd-unit-dir \
		--without-crond-dir CC="${CROSS}gcc" CFLAGS=-Os LDFLAGS=-static --quiet
	make -s -j"$JOBS" libs
	make -s -C misc -j"$JOBS" mke2fs chattr
	"${CROSS}strip" -o "$OUT/mke2fs" misc/mke2fs; "${CROSS}strip" -o "$OUT/chattr" misc/chattr
}

# wpa_supplicant (WPA2 and WPA3 passwords), static, with libnl and the distribution's OpenSSL
wifi() {
	local nl=$OUT/libnl-root
	cd "$SRC/libnl"
	[ -f Makefile ] || ./configure --host=aarch64-linux-gnu --prefix=/usr --disable-shared --enable-static --disable-cli --quiet
	make -s -j"$JOBS"; make -s DESTDIR="$nl" install
	cp "$TOP/userland/wpa_supplicant/wpa_supplicant.config" "$SRC/wpa/wpa_supplicant/.config"
	make -C "$SRC/wpa/wpa_supplicant" -j"$JOBS" CC="${CROSS}gcc" LDFLAGS=-static \
		EXTRA_CFLAGS="-I$nl/usr/include/libnl3" \
		LIBS="-L$nl/usr/lib -lnl-genl-3 -lnl-3 $(pkg-config --static --libs libssl libcrypto) -lpthread -lm" \
		LIBS_c="-lpthread" wpa_supplicant wpa_cli
	"${CROSS}strip" -o "$OUT/wpa_supplicant" "$SRC/wpa/wpa_supplicant/wpa_supplicant"
	"${CROSS}strip" -o "$OUT/wpa_cli" "$SRC/wpa/wpa_supplicant/wpa_cli"
}

# Dropbear SSH server (key logins only) and scp, static
ssh() {
	cd "$SRC/dropbear"
	cp "$TOP/userland/dropbear/localoptions.h" localoptions.h
	[ -f Makefile ] || ./configure --host=aarch64-linux-gnu --enable-static --disable-zlib --disable-pam \
		--disable-lastlog --disable-utmp --disable-utmpx --disable-wtmp --disable-wtmpx --quiet
	make -s -j"$JOBS" PROGRAMS="dropbear dropbearkey scp"
	local p; for p in dropbear dropbearkey scp; do "${CROSS}strip" -o "$OUT/$p" "$p"; done
}

kernel() {
	local fw=$SRC/linux/external-firmware k=(make -C "$SRC/linux" -j"$JOBS" ARCH=arm64 CROSS_COMPILE="$CROSS")
	mkdir -p "$fw"/{panels,rtw88,rtl_bt}
	cp "$TOP"/kernel/firmware/panels/* "$fw/panels/"
	cp "$DL/rtw8821c_fw.bin" "$fw/rtw88/"
	cp "$DL"/rtl8821cs_{fw,config}.bin "$fw/rtl_bt/"
	cp "$SRC"/regdb/regulatory.db{,.p7s} "$fw/"
	(cd "$SRC/linux" && ARCH=arm64 CROSS_COMPILE="$CROSS" scripts/kconfig/merge_config.sh -m \
		"$TOP/kernel/configs/linux-rocknix-h700.config" "$TOP/kernel/configs/linux.fragment" >/dev/null)
	"${k[@]}" olddefconfig
	local want
	while read -r want; do   # refuse to build if Kconfig silently dropped something we need
		[[ $want == CONFIG_* ]] || continue
		grep -qxF "$want" "$SRC/linux/.config" || { echo "kernel option not honoured: $want" >&2; return 1; }
	done < "$TOP/kernel/configs/linux.fragment"
	"${k[@]}" Image modules allwinner/sun50i-h700-anbernic-rg34xx-sp.dtb \
		allwinner/sun50i-h700-anbernic-rg34xx-sp-v2-panel.dtb
	"${k[@]}" M="$SRC/joypad" DEVICE=H700 modules
	rm -rf "$OUT/modules"
	"${k[@]}" INSTALL_MOD_PATH="$OUT/modules" INSTALL_MOD_STRIP=1 modules_install
	"${k[@]}" M="$SRC/joypad" DEVICE=H700 INSTALL_MOD_PATH="$OUT/modules" INSTALL_MOD_STRIP=1 modules_install
	rm -f "$OUT"/modules/lib/modules/*/{build,source}
	cp "$SRC/linux/arch/arm64/boot/Image" "$OUT/"
	# Half as much to read from the card, and unpacked in 0.1 s. That needs U-Boot patch 0008: without it, it takes longer
	# than it saves, as gzip does.
	# U-Boot wants independent blocks, and not the older format that the kernel's own Image.lz4 has.
	lz4 -12 -f -q -BI "$OUT/Image" "$OUT/Image.lz4"
	cp "$SRC/linux/arch/arm64/boot/dts/allwinner/sun50i-h700-anbernic-rg34xx-sp.dtb" "$OUT/rg34xx-sp.dtb"
	cp "$SRC/linux/arch/arm64/boot/dts/allwinner/sun50i-h700-anbernic-rg34xx-sp-v2-panel.dtb" "$OUT/rg34xx-sp-v2-panel.dtb"
}

image() {
	local r=$OUT/rootfs b=$OUT/boot.vfat img=$OUT/rg34xxsp.img
	rm -rf "$r"; mkdir -p "$r"/{dev,proc,sys,run,tmp,root,mnt,etc,var,lib}
	cp -a "$OUT/busybox-root/." "$r/"
	cp -a "$OUT/modules/lib/." "$r/lib/"
	cp -a "$TOP/rootfs/overlay/." "$r/"; find "$r" -name .DS_Store -delete   # macOS Finder files
	install -m755 "$OUT"/{rgctl,rg-good,wpa_supplicant,wpa_cli} "$r/usr/sbin/"
	install -m755 "$OUT/mke2fs" "$r/sbin/"; install -m755 "$OUT/chattr" "$r/bin/"   # in place of BusyBox's
	ln -sfn /run "$r/var/run"; ln -sfn /run/log "$r/var/log"
	install -m755 "$OUT"/dropbear{,key} "$r/usr/sbin/"; install -m755 "$OUT/scp" "$r/usr/bin/"
	chmod 600 "$r/etc/shadow"
	# Built apart, in a container (see the README); included when their folders are here
	local p; for p in frontend n64 bluetooth samba; do [ ! -d "$OUT/$p" ] || { mkdir -p "$r/opt"; cp -a "$OUT/$p" "$r/opt/"; chmod -R go-w "$r/opt/$p"; }; done
	# A film for the start, if you have one. Not in git: see the README
	[ ! -f "$TOP/local/splash/splash.ivf" ] || [ ! -d "$r/opt/frontend" ] || install -m644 "$TOP/local/splash/splash.ivf" "$r/opt/frontend/"
	chmod 700 "$r/root"

	rm -f "$b" "$OUT/root.ext4" "$img"
	truncate -s ${BOOT_MB}M "$b"; mkfs.vfat -F 32 -n RG34BOOT "$b" >/dev/null
	mmd -i "$b" ::/extlinux
	cp "$TOP/bootloader/extlinux/extlinux.conf" "$OUT/extlinux.conf"
	# With the program that plays it, the film starts as soon as the LCD is on
	if [ -f "$OUT/rg-start" ] && [ -f "$TOP/local/splash/splash.ivf" ]; then
		"$TOP/tools/early-film.sh" pack "$OUT/rg-start" "$TOP/local/splash/splash.ivf" "$OUT/film.cpio.gz"
		sed -i 's,^\([[:space:]]*\)kernel .*,&\n\1initrd /film.cpio.gz,' "$OUT/extlinux.conf"
		mcopy -i "$b" "$OUT/film.cpio.gz" ::/
	fi
	mcopy -i "$b" "$OUT/extlinux.conf" ::/extlinux/
	mcopy -i "$b" "$OUT/Image.lz4" "$OUT/rg34xx-sp.dtb" "$OUT/rg34xx-sp-v2-panel.dtb" ::/
	# The only way to log in (see rg-keys). Not in git, and can be put on the card later as well
	if [ -f "$TOP/local/authorized_keys" ]; then mcopy -i "$b" "$TOP/local/authorized_keys" ::/
	else echo "note: no local/authorized_keys, so nobody can log in until a key is put on the boot partition"; fi
	truncate -s ${ROOT_MB}M "$OUT/root.ext4"
	fakeroot sh -c 'chown -hR 0:0 "$1" && mke2fs -q -t ext4 -L rg34root -d "$1" "$2"' _ "$r" "$OUT/root.ext4"

	truncate -s $((16 + BOOT_MB + ROOT_MB))M "$img"
	sfdisk -q "$img" <<-PT
		label: dos
		label-id: 0x$DISK_ID
		start=16MiB, size=${BOOT_MB}MiB, type=c, bootable
		start=$((16 + BOOT_MB))MiB, size=${ROOT_MB}MiB, type=83
	PT
	dd if="$OUT/u-boot-sunxi-with-spl.bin" of="$img" bs=1K seek=8 conv=notrunc status=none
	dd if="$b" of="$img" bs=1M seek=16 conv=notrunc status=none
	dd if="$OUT/root.ext4" of="$img" bs=1M seek=$((16 + BOOT_MB)) conv=notrunc status=none
	(cd "$OUT" && sha256sum rg34xxsp.img | tee rg34xxsp.img.sha256)
}

if [ $# -eq 0 ]; then set -- fetch unpack atf uboot busybox ext4 wifi ssh kernel image; fi
for step in "$@"; do
	case $step in deps|fetch|unpack|atf|uboot|busybox|ext4|wifi|ssh|kernel|image) ;; *) sed -n 2,6p "$0"; exit 64 ;; esac
	[ "$step" = deps ] || check_folder
	echo "== $step"; ( "$step" )
done

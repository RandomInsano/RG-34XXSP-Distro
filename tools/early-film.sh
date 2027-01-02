#!/bin/bash
# A film that plays as soon as the LCD is on: puts it and the program that plays it into one file, which the boot loader
# loads together with the kernel. The kernel stays as it is.
#   tools/early-film.sh pack RG-START FILM FILE            RG-START comes from userland/frontend/build.sh start
#   tools/early-film.sh install FILE [root@ADDRESS]        put FILE on the handheld's boot partition, for the next start
#   tools/early-film.sh remove [root@ADDRESS]              start without it again
# If the handheld does not start any more: put the card in a computer and, on RG34BOOT, rename extlinux/before-film.conf to
# extlinux.conf.
set -euo pipefail
usage() { sed -n '2,9s/^# \{0,1\}//p' "$0"; exit 64; }
handheld() { ssh -o ConnectTimeout=8 "$host" "$@"; }

pack() {
	d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
	mkdir -p "$d/root"
	install -m755 "$1" "$d/root/init"; install -m644 "$2" "$d/root/splash.ivf"
	(cd "$d/root" && printf 'init\nsplash.ivf\n' | cpio -o -H newc -R 0:0 2>/dev/null) | gzip -9 > "$d/film"
	mv "$d/film" "$3"; ls -l "$3"
}

# The boot loader gives up on an entry whose file is missing, so the file comes first, whole, and the settings after it.
on_boot_partition='set -e; B=/run/rg-boot; mkdir -p $B; mount -t vfat /dev/mmcblk0p1 $B; trap "cd /; umount $B; rmdir $B" EXIT; cd $B'
install_() {
	local sum; sum=$(openssl dgst -sha256 -r "$1" | cut -d' ' -f1)
	handheld "$on_boot_partition"'
		cat > film.new; sync; echo "'"$sum"'  film.new" | sha256sum -c >/dev/null || { rm film.new; echo "it did not arrive whole" >&2; exit 1; }
		mv film.new film.cpio.gz; sync
		grep -q "initrd /film.cpio.gz" extlinux/extlinux.conf || {
			cp extlinux/extlinux.conf extlinux/before-film.conf; sync
			sed "s,^\([[:space:]]*\)kernel .*,&\n\1initrd /film.cpio.gz," extlinux/extlinux.conf > extlinux/new.conf; sync
			mv extlinux/new.conf extlinux/extlinux.conf; sync
		}
		ls -l . extlinux; cat extlinux/extlinux.conf' < "$1"
}
remove() {
	handheld "$on_boot_partition"'
		[ -e extlinux/before-film.conf ] || { echo "there is none"; exit; }
		mv extlinux/before-film.conf extlinux/extlinux.conf; sync; rm -f film.cpio.gz; sync; cat extlinux/extlinux.conf'
}

command=${1:-}; shift || usage
case $command in
pack) [ $# = 3 ] || usage; pack "$@" ;;
install) [ $# = 1 ] || [ $# = 2 ] || usage; host=${2:-root@10.34.34.1}; install_ "$1" ;;
remove) [ $# -le 1 ] || usage; host=${1:-root@10.34.34.1}; remove ;;
*) usage ;;
esac

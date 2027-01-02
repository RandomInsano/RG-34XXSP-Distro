#!/bin/bash
# Update the system on the handheld over the USB cable, from this folder as it is now, on a Mac or Linux:
#   tools/update-handheld.sh [root@ADDRESS]           build the menus, then install what changed
#   tools/update-handheld.sh --undo [root@ADDRESS]    go back to before the last update
# It installs the files in rootfs/overlay/, the game menus and the settings of Bluetooth. The Bluetooth service is only
# built in a container (userland/bluetooth/build.sh). Name the folder that makes to install the service too:
#   BLUETOOTH=/out/bluetooth tools/update-handheld.sh
# The same for the emulators (userland/frontend/build.sh; those it has are installed, the others stay as they are):
#   EMULATORS=/out/frontend tools/update-handheld.sh
# The film for the start goes along when there is a local/splash/splash.ivf.
# The rest stays as it is: games and saves, settings, paired devices, the Wi-Fi password, and what takes a full build
# (kernel, BusyBox, graphics driver); for that, write a new image to the card.
# Files deleted from rootfs/overlay/ are not removed from the handheld.
# Needs what userland/frontend/BUILD.md lists for ci/build-here.sh.
set -euo pipefail
undo=; [ "${1:-}" != --undo ] || { undo=1; shift; }
host=${1:-root@10.34.34.1}
[[ $# -le 1 && $host != -* ]] || { sed -n '2,14s/^# \{0,1\}//p' "$0"; exit 64; }
cd "$(dirname "$0")/.."
handheld() { ssh -o ConnectTimeout=8 "$host" "$@"; }
service=${BLUETOOTH:-}
[ -z "$service" ] || [ -x "$service/bin/rg-bt" ] || { echo "update: no Bluetooth service in $service" >&2; exit 1; }
emulators=${EMULATORS:-}
[ -z "$emulators" ] || [ -d "$emulators/cores" -a -d "$emulators/lib" ] || { echo "update: no emulators in $emulators" >&2; exit 1; }

handheld 'grep -qx ID=rg34xxsp /etc/os-release && [ -d /opt/frontend/cores ]' ||
	{ echo "update: $host does not answer, or is not a handheld with the game menus" >&2; exit 1; }
if [ -n "$undo" ]; then handheld rg-update undo; exit; fi

menus=userland/frontend
libraries=$menus/target/handheld-libraries
new=$(mktemp -d); trap 'rm -rf "$new"' EXIT

# Linked against exactly the libraries it will run with
rm -rf "$libraries"; mkdir -p "$libraries"
if [ -n "$emulators" ]; then cp "$emulators"/lib/* "$libraries/"
else handheld 'cd /opt/frontend/lib && tar c ld-linux-aarch64.so.1 libc.so.6 libm.so.6 libgcc_s.so.1 libasound.so.2' | tar x -C "$libraries"; fi
"$menus/ci/build-here.sh" "$libraries"

# New files too, but none that git ignores, such as .DS_Store
git ls-files -z --cached --others --exclude-standard rootfs/overlay | while IFS= read -r -d '' file; do
	to=$new/${file#rootfs/overlay/}
	mkdir -p "$(dirname "$to")"; cp -P "$file" "$to"
	[ -L "$to" ] || if [ -x "$file" ]; then chmod 755 "$to"; else chmod 644 "$to"; fi
done
chmod 600 "$new/etc/shadow"
install -d "$new/opt/frontend/bin" "$new/opt/frontend/data"
install -m755 "$menus/target/aarch64-unknown-linux-gnu/release/rg-front" "$new/opt/frontend/bin/"
install -m644 "$menus/alsa.conf" "$new/opt/frontend/data/"
install -m755 "$menus/frontend" "$new/opt/frontend/"
[ ! -f local/splash/splash.ivf ] || install -m644 local/splash/splash.ivf "$new/opt/frontend/"
if [ -n "$emulators" ]; then
	install -d "$new/opt/frontend/cores" "$new/opt/frontend/lib"
	install -m755 "$emulators"/cores/*.so "$new/opt/frontend/cores/"; install -m755 "$emulators"/lib/* "$new/opt/frontend/lib/"
elif ! handheld '[ -e /opt/frontend/cores/n64_gliden64.so ]'; then
	echo "update: the menus will not find the Nintendo 64 emulator, which this handheld does not have yet; see EMULATORS in $0" >&2
fi
# Only the launcher: the emulator itself takes a full build
if handheld '[ -d /opt/n64 ]'; then install -d "$new/opt/n64"; install -m755 userland/mupen64plus/n64 "$new/opt/n64/"; fi
if handheld '[ -d /opt/bluetooth ]'; then
	install -d "$new/opt/bluetooth/data"
	install -m644 userland/bluetooth/{alsa,bus,main}.conf "$new/opt/bluetooth/data/"
	if [ -n "$service" ]; then
		install -d "$new/opt/bluetooth/bin" "$new/opt/bluetooth/lib"
		install -m755 "$service/bin/rg-bt" "$new/opt/bluetooth/bin/"
		install -m755 "$service/lib/libasound_module_pcm_rg.so" "$new/opt/bluetooth/lib/"
	else echo "update: the Bluetooth service stays as it is; see BLUETOOTH in $0 if userland/bluetooth/*.c changed"; fi
fi
touch "$new/.complete"

# Its own rg-update installs it, as the handheld may have none yet. ".complete" goes last.
(cd "$new" && COPYFILE_DISABLE=1 tar -cf - --format ustar etc usr opt .complete) |
	handheld 'rm -rf /.update/new && mkdir -p /.update/new && tar xo -C /.update/new && chown -hR 0:0 /.update/new'
handheld 'cp /.update/new/usr/sbin/rg-update /tmp/ && sh /tmp/rg-update apply; r=$?; rm -f /tmp/rg-update; exit $r'

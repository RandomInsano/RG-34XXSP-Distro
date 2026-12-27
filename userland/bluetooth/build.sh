#!/bin/bash
# Bluetooth for the RG34XX SP: BlueZ, BlueALSA and a bus for them from Ubuntu, and rg-bt, which runs them.
# Runs inside an ubuntu:26.04 arm64 container as root, with this folder at /s; writes a
# self-contained folder to /out/bluetooth:
#   build.sh deps, build, bundle
# The licences are in /out/bluetooth/licences: BlueZ is GPL and LGPL, BlueALSA MIT, dbus-daemon GPL or AFL.
set -euo pipefail
S=$(cd "$(dirname "$0")" && pwd); P=${OUT:-/out}/bluetooth
OPT="-O2 -mcpu=cortex-a53 -mno-outline-atomics -Wall -Wextra -Werror -D_GNU_SOURCE"

deps() {
	apt-get update -qq
	DEBIAN_FRONTEND=noninteractive apt-get install -yqq --no-install-recommends gcc libc6-dev pkg-config binutils \
		bluez bluez-alsa-utils dbus-daemon libglib2.0-dev libasound2-dev >/dev/null
}

build() {
	mkdir -p "$P"/{bin,lib,data}
	gcc $OPT -o "$P/bin/rg-bt" "$S/rg-bt.c" "$S/sound.c" $(pkg-config --cflags --libs gio-unix-2.0) -lm -pthread
	# Loaded into the emulators' own ALSA, so it goes with them: see alsa.conf there
	gcc $OPT -DPIC -shared -fPIC -o "$P/lib/libasound_module_pcm_rg.so" "$S/pcm-rg.c" -lasound
	strip "$P/bin/rg-bt" "$P/lib/libasound_module_pcm_rg.so"
}

# The handheld has no shared libraries of its own: bring the loader and everything needed.
bundle() {
	local L=/usr/lib/aarch64-linux-gnu f p n=0 m=-1
	cp -L /usr/libexec/bluetooth/bluetoothd /usr/bin/bluealsa /usr/bin/dbus-daemon "$P/bin/"
	cp -L "$L/ld-linux-aarch64.so.1" "$P/lib/"
	while [ $n != $m ]; do
		m=$n
		for f in $(ldd "$P"/bin/* "$P"/lib/*.so* 2>/dev/null | awk '$3 ~ /^\/(usr|lib)/ {print $3}' | sort -u); do cp -L --update=none "$f" "$P/lib/"; done
		n=$(ls "$P/lib" | wc -l)
	done
	cp "$S/bus.conf" "$S/main.conf" "$S/alsa.conf" "$P/data/"
	mkdir -p "$P/licences"
	for p in bluez bluez-alsa-utils dbus-daemon libglib2.0-0t64; do cp -L "/usr/share/doc/$p/copyright" "$P/licences/$p" 2>/dev/null || true; done
	chmod -R u+rwX,go+rX,go-w "$P"
	du -sh "$P" "$P"/*
}
"${@:-true}"

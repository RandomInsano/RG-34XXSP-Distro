#!/bin/bash
# Run examples/try-hardware on the handheld: ci/try-hardware.sh root@ADDRESS [SECONDS FOR THE BUTTONS]
# Build it first, with ci/build-here.sh. Nothing is installed: it runs from memory, with the libraries and an emulator
# of the menus that are there. Those are away meanwhile, and start again afterwards.
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: ci/try-hardware.sh root@ADDRESS [SECONDS]" >&2; exit 64; }
host=$1 seconds=${2:-60}
cd "$(dirname "$0")/.."
ssh "$host" 'cat > /tmp/try-hardware' < target/aarch64-unknown-linux-gnu/release/examples/try-hardware
ssh "$host" sh -s "$((seconds))" <<'E2'
menus=/opt/frontend
# rg-screen starts the menus, and init starts rg-screen. While it is paused, neither comes back.
screen=$(pidof rg-screen)
back() { rm -f /tmp/try-hardware /tmp/try-hardware.nes; kill -CONT $screen; }
trap back EXIT; trap 'exit 1' HUP INT TERM
kill -STOP $screen; killall rg-front ld-linux-aarch64.so.1 2>/dev/null; sleep 1
chmod +x /tmp/try-hardware
ALSA_CONFIG_PATH=$menus/data/alsa.conf $menus/lib/ld-linux-aarch64.so.1 --library-path $menus/lib \
	/tmp/try-hardware $menus/cores/fceumm.so "$1"
E2

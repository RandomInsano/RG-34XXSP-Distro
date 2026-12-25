#!/bin/bash
# Run examples/measure-battery on the handheld, on its USB cable: ci/measure-battery.sh root@ADDRESS [ROUNDS]
# Build it first, with ci/build-here.sh LIBRARIES --example measure-battery. A round takes 70 seconds.
# The battery has to be at 85 % or less: above that, the charger slows down by itself. The menus are away meanwhile, and start again afterwards.
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: ci/measure-battery.sh root@ADDRESS [ROUNDS]" >&2; exit 64; }
host=$1 rounds=${2:-4}
cd "$(dirname "$0")/.."
ssh "$host" 'cat > /tmp/measure-battery' < target/aarch64-unknown-linux-gnu/release/examples/measure-battery
ssh "$host" sh -s "$((rounds))" <<'E2'
menus=/opt/frontend
cable=/sys/class/power_supply/axp20x-usb/input_current_limit
before=$(cat $cable)
# rg-screen starts the menus, and init starts rg-screen. While it is paused, neither comes back.
screen=$(pidof rg-screen)
back() { rm -f /tmp/measure-battery; echo "$before" > $cable; kill -CONT $screen; }
trap back EXIT; trap 'exit 1' HUP INT TERM
kill -STOP $screen; killall rg-front ld-linux-aarch64.so.1 2>/dev/null; sleep 1
chmod +x /tmp/measure-battery
$menus/lib/ld-linux-aarch64.so.1 --library-path $menus/lib /tmp/measure-battery "$1"
E2

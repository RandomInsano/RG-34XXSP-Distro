#!/bin/bash
# Boot the built kernel and SD image in QEMU's generic arm64 machine.
# Checks the kernel, BusyBox userland and scripts, NOT the RG34XX SP's own hardware.
# RG_SCREEN reaches rg-games, whose words for the person waiting then come out here.
# Works on a copy, on a card of 4 GiB: the first start adds the games drive and restarts.
#   tests/test-qemu.sh DIR      (DIR holds Image and rg34xxsp.img; default: build/out)
set -euo pipefail
D=${1:-$(cd "$(dirname "$0")/.." && pwd)/build/out}
ACCEL=(-cpu cortex-a53); [ "$(uname -s)" = Darwin ] && ACCEL=(-accel hvf -cpu host)
cp "$D/rg34xxsp.img" "$D/test-card.img"
python3 -c 'import os, sys; os.truncate(sys.argv[1], 4 << 30)' "$D/test-card.img"
exec qemu-system-aarch64 -M virt "${ACCEL[@]}" -smp 4 -m 1024 -nographic -nic none \
	-kernel "$D/Image" -append "root=PARTUUID=34885350-02 rootwait rw console=ttyAMA0 loglevel=4 RG_SCREEN=/dev/ttyAMA0" \
	-drive "file=$D/test-card.img,format=raw,if=none,id=sd" -device virtio-blk-device,drive=sd

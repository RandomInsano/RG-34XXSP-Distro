#!/bin/bash
# Boot the built kernel and SD image in QEMU's generic arm64 machine.
# Checks the kernel, BusyBox userland and scripts, NOT the RG34XX SP's own hardware.
#   tests/test-qemu.sh DIR      (DIR holds Image and rg34xxsp.img)
set -euo pipefail
D=${1:-$HOME/rg34xxsp-work/out}
ACCEL=(-cpu cortex-a53); [ "$(uname -s)" = Darwin ] && ACCEL=(-accel hvf -cpu host)
exec qemu-system-aarch64 -M virt "${ACCEL[@]}" -smp 4 -m 1024 -nographic -nic none -no-reboot -snapshot \
	-kernel "$D/Image" -append "root=PARTUUID=34885350-02 rootwait rw console=ttyAMA0 loglevel=4" \
	-drive "file=$D/rg34xxsp.img,format=raw,if=none,id=sd" -device virtio-blk-device,drive=sd

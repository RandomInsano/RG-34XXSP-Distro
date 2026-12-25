#!/bin/bash
# EXPERIMENT: Mesa's Vulkan driver (panvk) for the Mali-G31, with the fix Gopher64 needs.
# Same container as ../mupen64plus/build.sh, after "mesa.sh deps", "mesa.sh source_" and "mesa.sh tools".
# Folder of this script is mounted on /g. Result: /opt/panvk/lib/libvulkan_panfrost.so
set -euo pipefail
O="-O3 -mcpu=cortex-a53"; cd /work/mesa
patch -p1 -N < /g/patches/mesa-panvk-gopher64.patch || grep -q "atom_cx->atom_opc" src/panfrost/compiler/bifrost/bifrost/bi_schedule.c
# b_ndebug=false: keep the driver's own checks. They stop on a bad GPU program instead of hanging the GPU.
[ -d /work/panvk-build ] || meson setup /work/panvk-build -Dgallium-drivers= -Dvulkan-drivers=panfrost -Dplatforms= -Dglx=disabled -Dopengl=false \
	-Dgles1=disabled -Dgles2=disabled -Degl=disabled -Dgbm=disabled -Dbuildtype=release -Db_ndebug=false -Dvalgrind=disabled -Dlibunwind=disabled \
	-Dlmsensors=disabled -Dllvm=disabled -Dmesa-clc=system -Dprecomp-compiler=system -Dprefix=/opt/panvk -Dlibdir=lib -Dc_args="$O" -Dcpp_args="$O"
ninja -C /work/panvk-build install; strip /opt/panvk/lib/libvulkan_panfrost.so; ls -l /opt/panvk/lib

#!/bin/bash
# Mupen64Plus for the RG34XX SP. An image has it when its folder is there at build.sh image: see the README.
# Runs inside an ubuntu:26.04 arm64 container as root; writes a self-contained folder to /out/n64.
set -euo pipefail
OPT="-O3 -mcpu=cortex-a53 -fno-plt -mno-outline-atomics"; J=$(nproc); P=/out/n64
src() {	# src NAME REPO COMMIT
	[ -d "/work/$1" ] && return; git init -q "/work/$1"; cd "/work/$1"
	git fetch -q --depth 1 "https://github.com/$2" "$3"; git checkout -q FETCH_HEAD
}
deps() {
	apt-get update -qq
	DEBIAN_FRONTEND=noninteractive apt-get install -yqq --no-install-recommends build-essential git ca-certificates cmake pkg-config nasm python3 \
		libsdl2-dev libpng-dev zlib1g-dev libminizip-dev libspeexdsp-dev libgles-dev libegl-dev libfreetype-dev libboost-dev libzstd-dev \
		libgl1-mesa-dri libegl-mesa0 libgbm1 libgles2 libasound2t64 patchelf >/dev/null
}
sources() {
	src core mupen64plus/mupen64plus-core eb403312affbf1e17ad3338367e9a998b2dc90a0
	src rice mupen64plus/mupen64plus-video-rice d59b63b2edf8a6946ec47be645ad62a75ad7b3aa
	src ui mupen64plus/mupen64plus-ui-console 53926825bbefafa128e035e6ce05fb2f129065b4
	src audio mupen64plus/mupen64plus-audio-sdl 2622ef76a67264c0576a5e7dd81d13a564937207
	src input mupen64plus/mupen64plus-input-sdl 744d5c02840dbcaad2e8ebbd762409328fc536cd
	src rsp mupen64plus/mupen64plus-rsp-hle ca44fa35480c337c3c927bfb6fe39c0748180a8e
	src gliden64 gonetz/GLideN64 a04081ad6a966a9413bea63a55f502e0dc98bb18
}
# The buttons for the menus, which know who plays with which controller. The program n64 uses input-sdl.
buttons() {
	mkdir -p "$P/bin"
	gcc $OPT -shared -fPIC -Wall -Wextra -Werror -I/work/core/src/api /s/buttons.c -o "$P/bin/mupen64plus-input-rg.so"
}
build() {
	# Profile-guided: the compiler uses recordings of real gameplay (profile.tgz, made by train.sh). With gliden64-speed.py
	# +12% in Conker's inn, +1% in Perfect Dark, -5% in Harvest Moon's intro (which runs at twice real speed). "PGO=gen build.sh build" makes the version that records.
	local d f PF=; mkdir -p "$P"/{bin,lib,data}
	case "${PGO:-use}" in
		gen) PF="-fprofile-generate -fprofile-update=prefer-atomic" ;;
		use) [ -f /s/profile.tgz ] && PF="-fprofile-use -fprofile-correction -fprofile-partial-training -Wno-missing-profile -Wno-coverage-mismatch -Wno-error=coverage-mismatch" ;;
	esac
	find /work/{core,rsp,gl-build} \( -name '*.o' -o -name '*.gcda' \) -delete 2>/dev/null || true
	[ "${PGO:-use}" != use ] || [ -z "$PF" ] || tar xzf /s/profile.tgz -C /
	python3 /s/patches/core-skip-repeat-checks.py /work/core/src/device/r4300/new_dynarec/new_dynarec.c
	python3 /s/patches/core-sound-sets-pace.py /work/core/src/main/main.c
	python3 /s/patches/core-graphics-thread.py /work/core/src
	for d in core rice audio input rsp ui; do
		echo "= $d"; f="$OPT -flto=$J"; case $d in core|rsp) f="$f $PF" ;; esac
		make -s -C "/work/$d/projects/unix" -j"$J" all OPTFLAGS="$f" USE_GLES=1 VULKAN=0 OSD=0 NETPLAY=0 \
			APIDIR=/work/core/src/api COREDIR=./ PLUGINDIR=./ SHAREDIR=./ > "/work/$d.log" 2>&1 || { tail -25 "/work/$d.log"; return 1; }
		cp /work/"$d"/projects/unix/{*.so*,mupen64plus} "$P/bin/" 2>/dev/null || true
	done
	buttons
	cp -r /work/core/data/* /work/rice/data/* /work/input/data/* "$P/data/"; cp /work/core/roms/* "$P/data/" 2>/dev/null || true
	echo "= gliden64"
	python3 /s/patches/gliden64-screenshot-gles.py /work/gliden64/src/Graphics/OpenGLContext/mupen64plus/mupen64plus_DisplayWindow.cpp
	python3 /s/patches/gliden64-speed.py /work/gliden64/src
	python3 /s/patches/gliden64-hardware-filter.py /work/gliden64/src
	python3 /s/patches/gliden64-keep-shaders.py /work/gliden64/src
	python3 /s/patches/gliden64-shader-threads.py /work/gliden64/src
	cd /work/gliden64/src; bash getRevision.sh >/dev/null 2>&1 || true
	cmake -S . -B /work/gl-build -DCMAKE_BUILD_TYPE=Release -DMUPENPLUSAPI=On -DUSE_SYSTEM_LIBS=On -DEGL=On -DMESA=On -DVEC4_OPT=On -DCRC_ARMV8=On \
		-DCMAKE_AR=/usr/bin/gcc-ar -DCMAKE_RANLIB=/usr/bin/gcc-ranlib -DCMAKE_SHARED_LINKER_FLAGS="-flto=$J" \
		-DCMAKE_C_FLAGS="$OPT $PF -flto=$J -march=armv8-a+crc" -DCMAKE_CXX_FLAGS="$OPT $PF -flto=$J -march=armv8-a+crc" -DMupenPlusApiDir=/work/core/src/api > /work/gl.log 2>&1 &&
	make -C /work/gl-build -j"$J" >> /work/gl.log 2>&1 || { tail -25 /work/gl.log; return 1; }
	find /work/gl-build -name 'mupen64plus-video-GLideN64.so' -exec cp {} "$P/bin/" \;
	cp ../ini/* "$P/data/" 2>/dev/null || true
	mkdir -p "$P/data/shaders"; cp /s/shaders/*.keys "$P/data/shaders/"
	# The launcher turns off fragment depth writes for speed. Games set to N64 depth compare need them (Harvest Moon 64).
	sed -i 's/^frameBufferEmulation\\N64DepthCompare=[12]/generalEmulation\\enableFragmentDepthWrite=1\n&/' "$P/data/GLideN64.custom.ini"
}
# The handheld has no shared libraries of its own: bring the loader, Mesa and everything they need.
bundle() {
	local L=/usr/lib/aarch64-linux-gnu f n=0 m=-1
	mkdir -p "$P/lib/gbm" "$P/lib/egl"
	local M=$L; [ -d /opt/mesa/lib ] && M=/opt/mesa/lib	# the small Mesa from mesa.sh, if it has been built
	export LD_LIBRARY_PATH=$M
	cp -L "$M"/gbm/dri_gbm.so "$P/lib/gbm/"; for f in libEGL_mesa.so.0 libgbm.so.1; do cp -L "$M/$f" "$P/lib/"; done; cp /usr/share/glvnd/egl_vendor.d/50_mesa.json "$P/lib/egl/"
	for f in libEGL.so.1 libGLESv2.so.2 libSDL2-2.0.so.0 libudev.so.1 libasound.so.2 ld-linux-aarch64.so.1; do cp -L "$L/$f" "$P/lib/"; done
	while [ $n != $m ]; do
		m=$n
		for f in $(ldd "$P"/bin/* "$P"/lib/*.so* "$P"/lib/gbm/*.so 2>/dev/null | awk '$3 ~ /^\/(usr|lib|opt)/ {print $3}' | sort -u); do cp -L --update=none "$f" "$P/lib/"; done
		n=$(ls "$P/lib" | wc -l)
	done
	cp /s/alsa.conf "$P/data/"
	grep -q "^\[H700 Gamepad\]" "$P/data/InputAutoCfg.ini" || cat /s/h700-gamepad.ini >> "$P/data/InputAutoCfg.ini"
	cp /s/n64 "$P/n64"; chmod 755 "$P/n64"
	du -sh "$P" "$P/lib"; ls -S "$P/lib" | head -6
}
"${@:-true}"

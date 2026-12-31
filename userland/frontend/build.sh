#!/bin/bash
# The front end and its libretro emulators for the RG34XX SP.
# Runs inside an ubuntu:26.04 arm64 container as root, with this folder at /s; writes a
# self-contained folder to /out/frontend:
#   build.sh deps, sources, cores [NAME...], front, bundle
#   build.sh start      only for a film at the start: /out/rg-start, for tools/early-film.sh
set -euo pipefail
S=$(cd "$(dirname "$0")" && pwd); P=${OUT:-/out}/frontend; W=${WORK:-/work}; J=${JOBS:-$(nproc)}
OPT="-O2 -mcpu=cortex-a53 -mno-outline-atomics"

# name, repository, commit, folder with the makefile, makefile, extra make options. patches/NAME/*.patch go on top.
CORES="
fceumm       libretro/libretro-fceumm          341f269794fb59d29f195f33fd256482e3232db4 . Makefile.libretro
snes9x       libretro/snes9x                   af870e0e46e02c64818d02db221040cc06d4aafc libretro Makefile
snes9x2010   libretro/snes9x2010               7ed573616f6d2048634d9408d73b201fe51c0cb7 . Makefile.libretro
genesis_plus_gx libretro/Genesis-Plus-GX       51348f65738b0c75f4b8b4488fbc67645e3769af . Makefile.libretro
picodrive    libretro/picodrive                dbdec263599e9aed2a845899ee7e2c32ee74ef0c . Makefile.libretro
gambatte     libretro/gambatte-libretro        c0d68b5558324305da54bd5d1a31af66c4b0bf5a . Makefile.libretro
mgba         libretro/mgba                     0756cfb071bf1031b60777cfa02efa360a015c32 . cmake
gpsp         libretro/gpsp                     5da4a3a1ed1305c9701d62cccdd0b6906b9f7013 . Makefile platform=arm64
pcsx_rearmed libretro/pcsx_rearmed             e18c57469424764a191275868fa292da5899cb42 . Makefile.libretro
mednafen_pce_fast libretro/beetle-pce-fast-libretro 2e08e70fdb558ad865b738d48ffab5b03c4716e7 . Makefile
stella2014   libretro/stella2014-libretro      7d1361e407e63f29e52892655069e5fb4096e691 . Makefile
handy        libretro/libretro-handy           bc55d462f0b2d6b073ea93dc552ebd73cec60fd1 . Makefile
mednafen_ngp libretro/beetle-ngp-libretro      a50d5ac288a81f2104ddf43195a4efdd15c72227 . Makefile
mednafen_wswan libretro/beetle-wswan-libretro  77d26500ac23f7d30ecfd4014a9ce2bdcbe67963 . Makefile
mednafen_vb  libretro/beetle-vb-libretro       3d8052cfee21bf3987545edc684c37f150155d4f . Makefile
n64_gliden64 libretro/mupen64plus-libretro-nx  8623e490a8773fcb6c10f424cebbdb0ac44e88ea . Makefile ARCH=aarch64 WITH_DYNAREC=aarch64 FORCE_GLES3=1 HAVE_THR_AL=0
"

deps() {
	apt-get update -qq
	DEBIAN_FRONTEND=noninteractive apt-get install -yqq --no-install-recommends build-essential cmake git ca-certificates pkg-config \
		python3 cargo libasound2-dev zlib1g-dev libgles-dev libegl-dev zip 7zip >/dev/null
}

each() {	# each FUNCTION [NAME...]: run it for every core, or for those named
	local f=$1 name repo commit dir mk opts; shift
	while read -r name repo commit dir mk opts; do
		[ -n "$name" ] || continue
		[ $# = 0 ] || [[ " $* " == *" $name "* ]] || continue
		"$f" "$name" "$repo" "$commit" "$dir" "$mk" $opts </dev/null
	done <<< "$CORES"
}

fetch_core() {
	[ -f "$W/$1/.fetched" ] && return
	rm -rf "${W:?}/$1"; git init -q "$W/$1"; cd "$W/$1"
	git fetch -q --depth 1 "https://github.com/$2" "$3"; git checkout -q FETCH_HEAD
	# Mupen64Plus-Next names a part that it has no address for, and doesn't need it
	[ ! -f .gitmodules ] || git submodule update -q --init --recursive --depth 1
	local p; for p in "$S/patches/$1"/*.patch; do [ ! -f "$p" ] || git apply "$p"; done
	touch .fetched
}
sources() { mkdir -p "$W"; each fetch_core "$@"; }

build_core() {
	local name=$1 dir=$4 mk=$5 so; shift 5
	mkdir -p "$P/cores"
	echo "= $name"
	# From the environment, so that the makefiles can still add their own flags
	if [ "$mk" = cmake ]; then	# mGBA
		(cmake -S "$W/$name" -B "$W/$name/b" -DCMAKE_BUILD_TYPE=Release -DBUILD_LIBRETRO=ON -DSKIP_LIBRARY=ON -DBUILD_QT=OFF -DBUILD_SDL=OFF \
			-DUSE_DISCORD_RPC=OFF -DCMAKE_C_FLAGS="$OPT" && make -C "$W/$name/b" -j"$J") > "$W/$name.log" 2>&1 || { tail -25 "$W/$name.log"; return 1; }
	else (cd "$W/$name/$dir" && CFLAGS=$OPT CXXFLAGS=$OPT make -f "$mk" platform=unix "$@" -j"$J") > "$W/$name.log" 2>&1 ||
		{ tail -25 "$W/$name.log"; return 1; }; fi
	so=$(find "$W/$name" -name '*_libretro.so' | head -n 1)
	[ -n "$so" ] || { echo "$name: no core was made" >&2; return 1; }
	strip -o "$P/cores/$name.so" "$so"
}
cores() { each build_core "$@"; }

front() {
	mkdir -p "$P/bin"
	CARGO_TARGET_DIR="$W/front" RUSTFLAGS="-C target-cpu=cortex-a53" \
		cargo build --release --locked --manifest-path "$S/Cargo.toml" -j"$J"
	cp "$W/front/release/rg-front" "$P/bin/"
}

# It runs before there is any system, so it brings everything in itself. The sound library is only named, never used: an
# empty one does, as Ubuntu has none to build in.
start() {
	mkdir -p "$W/empty"; rm -f "$W/empty/libasound.a"; ar rcs "$W/empty/libasound.a"
	CARGO_TARGET_DIR="$W/start" RUSTFLAGS="-C target-cpu=cortex-a53 -C target-feature=+crt-static -C strip=symbols -L native=$W/empty" \
		cargo build --release --locked --target "$(uname -m)-unknown-linux-gnu" --manifest-path "$S/Cargo.toml" --bin rg-start -j"$J"
	cp "$W/start/$(uname -m)-unknown-linux-gnu/release/rg-start" "${OUT:-/out}/"
	! ldd "${OUT:-/out}/rg-start" 2>/dev/null | grep '=>' || { echo "rg-start still needs libraries" >&2; return 1; }
}

# The handheld has no shared libraries of its own: bring the loader and everything needed.
bundle() {
	local L=/usr/lib/aarch64-linux-gnu f n=0 m=-1
	mkdir -p "$P/lib" "$P/data"
	cp -L "$L/ld-linux-aarch64.so.1" "$L/libasound.so.2" "$P/lib/"
	while [ $n != $m ]; do
		m=$n
		for f in $(ldd "$P"/bin/* "$P"/cores/*.so "$P"/lib/*.so* 2>/dev/null | awk '$3 ~ /^\/(usr|lib)/ {print $3}' | sort -u); do cp -L --update=none "$f" "$P/lib/"; done
		n=$(ls "$P/lib" | wc -l)
	done
	cp "$S/alsa.conf" "$P/data/"
	install -m755 "$S/frontend" "$P/frontend"
	chmod -R u+rwX,go+rX,go-w "$P"
	du -sh "$P" "$P"/*
}
"${@:-true}"

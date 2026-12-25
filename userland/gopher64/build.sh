#!/bin/bash
# EXPERIMENT, not part of the image: Gopher64 for the RG34XX SP, cross-compiled on a Mac.
# Needs: brew install llvm lld cmake; rustup toolchain install 1.101.0 -t aarch64-unknown-linux-gnu
# build.sh source                 get Gopher64 and patch it
# build.sh sysroot FILE.tgz       unpack the libraries to link with; make the file in the mupen64plus container:
#     apt-get install libgbm-dev libdrm-dev libasound2-dev libudev-dev libegl-dev libgles-dev libvulkan1
#     tar czhf FILE.tgz -C / usr/include usr/lib/aarch64-linux-gnu usr/lib/gcc usr/share/pkgconfig
# build.sh app                    build; the program ends up in $W/gopher64
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd); W=/tmp/g64; L=/opt/homebrew/opt/llvm/bin	# paths with spaces break the build, so work in /tmp
source_() {
	mkdir -p $W; git clone -q https://github.com/gopher64/gopher64 $W/src; cd $W/src
	git checkout -q fb7355a5615089ef763c2b1f89e7755f7a3723e3; git submodule update -q --init --recursive; git apply "$H/patches/gopher64.patch"
}
sysroot() {
	mkdir -p $W/sysroot; tar xzf "$1" -C $W/sysroot; cd $W/sysroot; ln -sfn usr/lib lib; cp usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1 usr/lib/
}
app() {
	cp "$H/toolchain.cmake" $W/tc.cmake; mkdir -p $W/bin; cp "$H/pkg-config" $W/bin/
	printf '#!/bin/sh\nexec %s/clang --target=aarch64-linux-gnu --sysroot=%s/sysroot -fuse-ld=lld "$@"\n' $L $W > $W/cross-gcc; chmod 755 $W/cross-gcc
	cd /tmp/g64/src; export PATH=/tmp/g64/bin:/opt/homebrew/opt/llvm/bin:/opt/homebrew/bin:/usr/bin:/bin:$HOME/.cargo/bin
	T=aarch64_unknown_linux_gnu; F="--target=aarch64-linux-gnu --sysroot=/tmp/g64/sysroot -fuse-ld=lld -flto=thin"
	export CC_$T=/opt/homebrew/opt/llvm/bin/clang CXX_$T=/opt/homebrew/opt/llvm/bin/clang++ AR_$T=/opt/homebrew/opt/llvm/bin/llvm-ar CFLAGS_$T="$F" CXXFLAGS_$T="$F" HOST_CC=/usr/bin/clang
	export CMAKE_TOOLCHAIN_FILE_$T=/tmp/g64/tc.cmake CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=/tmp/g64/cross-gcc
	export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_SYSROOT_DIR=/tmp/g64/sysroot PKG_CONFIG_LIBDIR=/tmp/g64/sysroot/usr/lib/aarch64-linux-gnu/pkgconfig:/tmp/g64/sysroot/usr/share/pkgconfig
	export BINDGEN_EXTRA_CLANG_ARGS_$T="--target=aarch64-linux-gnu --sysroot=/tmp/g64/sysroot" LIBCLANG_PATH=/opt/homebrew/opt/llvm/lib TMPDIR=/tmp/g64/tmp SDL_UNIX_CONSOLE_BUILD=1
	mkdir -p $TMPDIR; unset CFLAGS CPPFLAGS CXXFLAGS LDFLAGS PKG_CONFIG_PATH LIBRARY_PATH CPATH; export CARGO_TARGET_DIR=/tmp/g64/target
	cargo build --profile release-with-debug --no-default-features --target aarch64-unknown-linux-gnu "$@"
	$L/llvm-strip -o $W/gopher64 $W/target/aarch64-unknown-linux-gnu/release-with-debug/gopher64; ls -l $W/gopher64
}
case "${1:-}" in source) source_ ;; sysroot) sysroot "$2" ;; app) app ;; *) sed -n 2,9p "$0"; exit 64 ;; esac

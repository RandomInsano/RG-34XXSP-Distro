#!/bin/bash
# Build rg-front for the handheld on a Mac, without a container: ci/build-here.sh LIBRARIES [CARGO OPTION...]
# LIBRARIES is the lib folder of an earlier build (see BUILD.md): the program is linked against exactly what it will
# run with.
set -euo pipefail
[ -f "${1:-}/libc.so.6" ] || { echo "usage: ci/build-here.sh LIBRARIES [CARGO OPTION...]; see BUILD.md" >&2; exit 64; }
libraries=$(cd "$1" && pwd); shift
cd "$(dirname "$0")/.."
target=aarch64-unknown-linux-gnu
linker=$(command -v ld.lld) || { echo "build-here: ld.lld is missing; see BUILD.md" >&2; exit 1; }

# Linux development packages give libraries a name without a version.
link=$PWD/target/link; mkdir -p "$link"
name() { local file=$1; shift; printf 'INPUT(%s)\n' "$(printf '"%s" ' "$@")" > "$link/lib$file.so"; }
name c "$libraries/libc.so.6" "$libraries/ld-linux-aarch64.so.1"
name m "$libraries/libm.so.6"
name gcc_s "$libraries/libgcc_s.so.1"
name asound "$libraries/libasound.so.2"
for part in dl pthread rt util gcc; do echo '/* part of libc */' > "$link/lib$part.so"; done
clang --target=aarch64-linux-gnu -c ci/start.s -o "$link/start.o"

# Encoded, because this folder's path may contain spaces.
flags=(-Ctarget-cpu=cortex-a53 -Clinker-flavor=ld.lld "-Clinker=$linker" "-Clink-arg=-L$link" "-Clink-arg=$link/start.o"
	-Clink-arg=--dynamic-linker=/lib/ld-linux-aarch64.so.1)
CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${flags[*]}")
export CARGO_ENCODED_RUSTFLAGS
# alsa-sys asks pkg-config about ALSA, which a Mac does not have.
if [ "$(uname -s)" = Darwin ]; then
	export PKG_CONFIG="$PWD/ci/mac/pkg-config" PKG_CONFIG_ALLOW_CROSS=1
fi
cargo build --release --locked --target "$target" "$@"
echo "built in target/$target/release"

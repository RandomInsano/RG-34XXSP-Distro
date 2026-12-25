#!/bin/bash
# EXPERIMENT: Mesa with only the Mali (panfrost) driver, tuned for the Cortex-A53 and without LLVM.
# Same container as build.sh. LLVM is needed once, to compile the driver's built-in GPU programs.
set -euo pipefail
VER=26.3.3 SHA=36d5dd6f96244ceb3ab27e93cd20da63c8c57800151d032955d4d7adc81df025
OPT="-O3 -mcpu=cortex-a53"
S=/work/mesa T=/work/mesa-tools
COMMON=(-Dgallium-drivers=panfrost -Dvulkan-drivers= -Dplatforms= -Dglx=disabled -Dopengl=true -Dgles1=disabled -Dgles2=enabled
	-Degl=enabled -Dgbm=enabled -Dbuildtype=release -Db_ndebug=true -Dvalgrind=disabled -Dlibunwind=disabled -Dlmsensors=disabled -Dgallium-va=disabled)
deps() {
	DEBIAN_FRONTEND=noninteractive apt-get install -yqq --no-install-recommends meson ninja-build python3-mako python3-yaml python3-packaging \
		glslang-tools bison flex libdrm-dev libexpat1-dev libzstd-dev libudev-dev libglvnd-dev libelf-dev curl xz-utils \
		llvm-22-dev libclang-22-dev clang-22 libclang-cpp22-dev libclc-22-dev libllvmspirvlib-22-dev spirv-tools spirv-tools-dev >/dev/null
}
source_() {
	curl -fsSL -o /work/mesa.tar.xz "https://archive.mesa3d.org/mesa-$VER.tar.xz"; echo "$SHA  /work/mesa.tar.xz" | sha256sum -c
	mkdir -p $S; tar xf /work/mesa.tar.xz -C $S --strip-components=1; rm /work/mesa.tar.xz
}
tools() {
	cd $S; meson setup $T "${COMMON[@]}" -Dllvm=enabled -Dmesa-clc=enabled -Dprecomp-compiler=enabled >/work/mesa-tools.log
	local t; t=$(ninja -C $T -t targets all | grep -oE '^[^ :]*/(mesa_clc|vtn_bindgen2|panfrost_compile):' | tr -d :)
	ninja -C $T $t >>/work/mesa-tools.log; for f in $t; do cp $T/$f /usr/local/bin/; done; ls -l /usr/local/bin
}
driver() {
	cd $S; meson setup /work/mesa-build "${COMMON[@]}" -Dllvm=disabled -Dmesa-clc=system -Dprecomp-compiler=system -Dprefix=/opt/mesa -Dlibdir=lib \
		-Dc_args="$OPT" -Dcpp_args="$OPT" -Db_lto=${LTO:-false} >/work/mesa-build.log
	ninja -C /work/mesa-build install >>/work/mesa-build.log; strip /opt/mesa/lib/*.so* /opt/mesa/lib/gbm/*.so; ls -lL /opt/mesa/lib /opt/mesa/lib/gbm
}
"${@:-true}"

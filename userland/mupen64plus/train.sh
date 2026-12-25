#!/bin/sh
# Records gameplay for build.sh. On the handheld, with the "PGO=gen" version unpacked in the folder D:
#   train.sh D LASTFRAME ROM [mupen64plus options, e.g. --savestate FILE]     once per game
# Then: tar czf profile.tgz -C /tmp/pgo work     and put profile.tgz next to build.sh.
D=$1 last=$2 rom=$3; shift 3; H=$(mktemp -d)
for s in ThreadedVideo=True EnableFragmentDepthWrite=False EnableLegacyBlending=True EnableHybridFilter=False EnableCopyColorToRDRAM=0 \
	EnableCopyDepthToRDRAM=0 EnableN64DepthCompare=0 UseNativeResolutionFactor=1; do set -- --set "Video-GLideN64[${s%=*}]=${s#*=}" "$@"; done
GCOV_PREFIX=/tmp/pgo LD_LIBRARY_PATH=$D/lib __EGL_VENDOR_LIBRARY_DIRS=$D/lib/egl GBM_BACKENDS_PATH=$D/lib/gbm SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy \
HOME=$H XDG_RUNTIME_DIR=/run "$D/lib/ld-linux-aarch64.so.1" --library-path "$D/lib" "$D/bin/mupen64plus" --corelib "$D/bin/libmupen64plus.so.2" \
	--plugindir "$D/bin" --datadir "$D/data" --configdir "$H" --resolution 720x480 --noosd --gfx mupen64plus-video-GLideN64 --audio dummy --nospeedlimit \
	--set "Video-General[VerticalSync]=0" --testshots "$last" --sshotdir "$H" "$@" "$rom" >/dev/null 2>&1; r=$?
rm -rf "$H"; echo "exit $r, $(find /tmp/pgo -name '*.gcda' | wc -l) files recorded"; exit $r

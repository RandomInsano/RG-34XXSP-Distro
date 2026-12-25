#!/bin/bash
# Show a see-through notice over a Nintendo 64 game: ci/try-overlay.sh root@ADDRESS GAME-ON-THE-HANDHELD [SECONDS [look|squares]]
# Build examples/try-overlay first, with ci/build-here.sh. It measures the game's pictures with and without the notice,
# SECONDS for each of eight phases. With "look" it only shows the notice, for that long, and with
# "squares" how the display chip mixes colours, without a game. Nothing is installed: it runs from memory with the
# installed Mupen64Plus. The menus are away meanwhile, and start again afterwards.
set -euo pipefail
[ $# -ge 2 ] || { echo "usage: ci/try-overlay.sh root@ADDRESS GAME [SECONDS [look|squares]]" >&2; exit 64; }
host=$1 game=$2 seconds=${3:-5} look=${4:-}
cd "$(dirname "$0")/.."
ssh "$host" 'mkdir -p /tmp/try-overlay/saves; cat > /tmp/try-overlay/program' < target/aarch64-unknown-linux-gnu/release/examples/try-overlay
ssh "$host" sh -s "$((seconds))" "$(printf %q "$game")" "$look" <<'E2'
T=/tmp/try-overlay N=/opt/n64 L=/opt/n64/lib
# rg-screen starts the menus, and init starts rg-screen. While it is paused, neither comes back.
for p in /proc/[0-9]*; do read -r name < $p/comm 2>/dev/null; [ "$name" = rg-screen ] && screen="$screen ${p#/proc/}"; done
[ -n "$screen" ] || { echo "try-overlay: rg-screen is not running" >&2; exit 1; }
back() { rm -rf $T; kill -CONT $screen; }
trap back EXIT; trap 'exit 1' HUP INT TERM
kill -STOP $screen; pkill -f 'bin/rg-front$'; sleep 1
chmod +x $T/program
# The same as for play-n64 in the script "frontend"
export GBM_BACKENDS_PATH=$L/gbm __EGL_VENDOR_LIBRARY_DIRS=$L/egl LD_LIBRARY_PATH=$L ALSA_CONFIG_PATH=$N/data/alsa.conf
export HOME=/root/.n64 XDG_RUNTIME_DIR=/run N64_SHADERS=$N/data/shaders MESA_SHADER_CACHE_DISABLE=true
export SDL_AUDIODRIVER=alsa SDL_NO_SIGNAL_HANDLERS=1 SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1
timeout -s KILL $(($1 * 8 + 60)) $L/ld-linux-aarch64.so.1 --library-path $L $T/program "$2" $T/saves "$1" $3 > $T/out 2> $T/log
code=$?
cat $T/out; [ $code = 0 ] || tail -20 $T/log
exit $code
E2

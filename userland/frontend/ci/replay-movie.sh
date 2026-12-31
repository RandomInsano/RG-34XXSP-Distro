#!/bin/bash
# Run examples/replay-movie on the handheld, and look at its screen meanwhile:
#   ci/replay-movie.sh root@ADDRESS GAME MOVIE EMULATOR FIRST PICTURES fast|sound|screen [KHZ]
# EMULATOR is the name of one that is on the handheld, or a file (.so) here. MOVIE can be -, for some usual presses.
# KHZ is the speed of the processor meanwhile, such as 480000, the lowest.
# Build it first, with ci/build-here.sh. Nothing is installed: it runs from memory, with the libraries and emulators of the
# menus that are there. Those are away meanwhile, and start again afterwards.
set -euo pipefail
[[ $# = 7 || $# = 8 ]] || { sed -n '2,5s/^# \{0,1\}//p' "$0" >&2; exit 64; }
host=$1 game=$2 movie=$3 emulator=$4 first=$5 pictures=$6 mode=$7 khz=${8:-1416000}
core=; case $emulator in *.so) core=$emulator emulator=given; [ -f "$core" ] || { echo "replay-movie: no file $core" >&2; exit 66; };; esac
[[ $emulator =~ ^[a-z0-9_]+$ && $mode =~ ^(fast|sound|screen)$ ]] || { echo "replay-movie: no such emulator or mode" >&2; exit 64; }
program=$(cd "$(dirname "$0")/.." && pwd)/target/aarch64-unknown-linux-gnu/release/examples/replay-movie
to=/tmp/replay-movie
ssh "$host" "mkdir -p $to && cat > $to/program" < "$program"
ssh "$host" "cat > $to/game" < "$game"
[ -z "$core" ] || ssh "$host" "cat > $to/given.so" < "$core"
[ "$movie" = - ] || ssh "$host" "cat > $to/movie" < "$movie"
ssh "$host" sh -s "$emulator" "$((first))" "$((pictures))" "$mode" "$((khz))" <<'E2'
menus=/opt/frontend
# rg-screen starts the menus, and init starts rg-screen. While it is paused, neither comes back. It becomes rg-status, the
# status page, when the menus end soon after they started, as in one run after another. So it starts afresh in the end.
# Right after another run, init may still have to start it: wait for that.
tries=0
until screen=$(pidof rg-screen || pidof rg-status); do
	tries=$((tries + 1)); [ $tries -lt 20 ] || { echo "replay-movie: rg-screen is not running" >&2; exit 1; }
	sleep 0.5
done
# The clock is held by its limits. With another governor, the kernel would forget what S20hardware set for the usual one.
speed=/sys/devices/system/cpu/cpufreq/policy0
usual=$(cat $speed/scaling_max_freq) lowest=$(cat $speed/scaling_min_freq)
clock() { cat $speed/cpuinfo_min_freq > $speed/scaling_min_freq; echo "$2" > $speed/scaling_max_freq; echo "$1" > $speed/scaling_min_freq; }
back() { clock "$lowest" "$usual"; rm -rf /tmp/replay-movie; kill $screen; kill -CONT $screen; }
trap back EXIT; trap 'exit 1' HUP INT TERM
kill -STOP $screen
# More than once: right after another run, the menus may only just be starting.
for _ in 1 2 3 4; do killall frontend rg-front ld-linux-aarch64.so.1 2>/dev/null; sleep 0.5; done
cd /tmp/replay-movie; chmod +x program; clock "$5" "$5"
movie=movie; [ -f movie ] || movie=-
export ALSA_CONFIG_PATH=$menus/data/alsa.conf
[ ! -r /opt/bluetooth/data/alsa.conf ] || export ALSA_CONFIG_PATH=/opt/bluetooth/data/alsa.conf
core=$menus/cores/$1.so; [ ! -f given.so ] || core=./given.so
$menus/lib/ld-linux-aarch64.so.1 --library-path $menus/lib ./program "$core" game $movie "$2" "$3" "$4"
E2

#!/bin/bash
# Puts the hang recorder on the handheld over the USB cable; it starts by itself from then on.
#   debug/hang-log/install.sh [root@ADDRESS]
#   debug/hang-log/install.sh --remove [root@ADDRESS]    the recordings in /root/hang stay
# A new image does not have it: copy /root/hang off the card before writing one, and run this again after.
set -euo pipefail
remove=; [ "${1:-}" != --remove ] || { remove=1; shift; }
host=${1:-root@10.34.34.1}
[[ $# -le 1 && $host != -* ]] || { sed -n '2,5s/^# \{0,1\}//p' "$0"; exit 64; }
to=/etc/init.d/S05hanglog
if [ -n "$remove" ]; then ssh -o ConnectTimeout=8 "$host" "[ ! -e $to ] || { $to stop; rm $to; }"; echo "Removed."; exit; fi
ssh -o ConnectTimeout=8 "$host" "grep -qx ID=rg34xxsp /etc/os-release && { [ ! -e $to ] || $to stop; } &&
	cat > $to.new && chmod 755 $to.new && mv $to.new $to && $to start && sleep 2 && $to list" < "$(dirname "$0")/S05hanglog"

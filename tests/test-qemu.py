#!/usr/bin/env python3
"""Boot the image with test-qemu.sh, run checks on its console, power off. Exit 0 if all pass.
   tests/test-qemu.py [DIR]     (default: build/out)"""
import os, re, select, subprocess, sys, time
here = os.path.dirname(os.path.abspath(__file__))
p = subprocess.Popen([os.path.join(here, "test-qemu.sh")] + sys.argv[1:], stdin=subprocess.PIPE,
                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
log = b""
def until(pat, secs):
    global log
    end, start = time.time() + secs, len(log)
    while time.time() < end:
        if select.select([p.stdout], [], [], 0.5)[0]:
            d = os.read(p.stdout.fileno(), 65536)
            if not d: break
            log += d
        m = re.search(pat, log[start:])
        if m: return m
    return None
# Only a hang takes this long. Without a hardware accelerator, as on GitHub, filling the games drive takes 20 seconds or more.
LIMIT = 180
count = bad = 0
def run(cmd):
    global count
    count += 1   # numbered, so that a late answer is not taken for the next one's
    s = len(log)
    p.stdin.write(f"{cmd}; echo RC{count}=$?=\n".encode()); p.stdin.flush()
    m = until(rb"RC%d=(\d+)=" % count, LIMIT)
    out = log[s:].decode(errors="replace")
    if not m: sys.exit(f"FAIL no answer in {LIMIT} seconds, the rest was not tried: {cmd}\n{out[-1500:]}")
    return int(m[1]), out
def check(name, ok, detail=""):
    global bad; bad += not ok
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else "\n" + detail[-1500:]))
try:
    ok = until(rb"boot complete", LIMIT); check("boots to userland", bool(ok), log.decode(errors="replace"))
    if ok:
        time.sleep(1)
        for name, cmd in [
            ("kernel is 7.4", "uname -r | grep -x 7.4.0-rg34xxsp-4"),
            ("root is ext4, read-write", "grep -E '^/dev/[^ ]+ / ext4 rw' /proc/mounts && touch /root/t"),
            ("mounts", "mountpoint -q /run && mountpoint -q /tmp && mountpoint -q /dev/pts && mountpoint -q /sys/kernel/config"),
            ("PID 1 is busybox init", "readlink /proc/1/exe | grep busybox"),
            ("hostname", "[ $(hostname) = rg34xxsp ]"),
            ("mdev daemon running", "pidof mdev"),
            ("the driver for Xbox controllers is there", "modprobe xpad && lsmod | grep xpad"),
            ("gamepad driver loads", "modprobe rocknix-singleadc-joypad && lsmod | grep rocknix"),
            ("bluetooth module loads", "modprobe hci_uart && lsmod | grep hci_uart"),
            ("modules load by hardware ID", "modprobe -r hci_uart; modprobe -b 'of:NbluetoothT(null)Crealtek,rtl8821cs-btCrealtek,rtl8723bs-bt' && lsmod | grep hci_uart"),
            ("wpa_supplicant runs", "wpa_supplicant -v | grep 'v2.12.2' && wpa_cli -v | grep 'v2.12.2'"),
            ("Wi-Fi password is stored privately", "printf 'pass \"word\" 1\\n' | rg-wifi join 'My Net' 2>&1 | grep 'no Wi-Fi device' && grep -x 'ssid=4d79204e6574' /etc/wpa_supplicant.conf && grep -xF 'psk=\"pass \"word\" 1\"' /etc/wpa_supplicant.conf && [ $(stat -c %a /etc/wpa_supplicant.conf) = 600 ]"),
            ("no shell on USB or the screen", "! ps | grep -E '[g]etty|[r]g-console' && ! grep -E '^tty[2-9]|ttyGS' /etc/inittab && ! fuser /dev/tty2"),
            ("SSH server answers", "mkdir -p /etc/dropbear; dropbear -R -D /run/ssh -p 127.0.0.1:2222 -P /run/t.pid; sleep 1; (sleep 1) | nc 127.0.0.1 2222 | head -n 1 > /tmp/b; kill $(cat /run/t.pid); grep SSH-2.0-dropbear /tmp/b"),
            ("SSH keys come from the boot partition", "mount -t vfat /dev/vda1 /mnt && printf '\\357\\273\\277ssh-ed25519 AAAA one\\r\\n\\r\\nssh-ed25519 BBBB two' > /mnt/authorized_keys && umount /mnt && rg-keys && printf 'ssh-ed25519 AAAA one\\nssh-ed25519 BBBB two' | cmp - /run/ssh/authorized_keys && [ $(stat -c %a%u /run/ssh)$(stat -c %a%u /run/ssh/authorized_keys) = 70006000 ] && ! mountpoint -q /run/rg-keys"),
            ("without that file nobody can log in", "mount -t vfat /dev/vda1 /mnt && rm /mnt/authorized_keys && umount /mnt && ! rg-keys && [ -d /run/ssh ] && [ ! -e /run/ssh/authorized_keys ] && [ ! -e /root/.ssh ]"),
            ("short Wi-Fi password refused", "! echo short | rg-wifi join x"),
            ("Wi-Fi counts who needs it, also without a radio", "rg-wifi need a && rg-wifi need b && rg-wifi done a && [ \"$(ls /run/wifi-needs)\" = b ] && ! rg-wifi need ../x && ! rg-wifi need && rg-wifi done b && rg-wifi wake && [ -z \"$(ls /run/wifi-needs)\" ] && ! pidof wpa_supplicant"),
            ("no Wi-Fi region data error", "! dmesg | grep 'failed to load regulatory.db'"),
            # There is no radio here. userland/bluetooth is only in the image if it was built first
            ("Bluetooth does not run while nothing is paired", "! rg-bluetooth wanted && ! pidof bluetoothd && [ -d /run/rg-bluetooth ] && { [ ! -d /opt/bluetooth ] || rg-bluetooth state | grep -x 'radio idle'; }"),
            ("Bluetooth starts, and says that there is no radio", "[ ! -d /opt/bluetooth ] || { rg-bluetooth start && rg-bluetooth state | grep -x 'radio missing' && ! rg-bluetooth pair 00:11:22:33:44:55; }"),
            ("Bluetooth stops, and stays off", "[ ! -d /opt/bluetooth ] || { rg-bluetooth off && rg-bluetooth state | grep -x 'radio off' && ! rg-bluetooth look && ! ps | grep '[o]pt/bluetooth' && rm /etc/rg-bluetooth-off; }"),
            ("tone without a sound card", "! rgctl tone 50"),
            ("panel driver built in", "ls /sys/bus/spi/drivers | grep -i panel"),
            ("acpid running (power key)", "pidof acpid"),
            # The game menus, if they are there, first look for a screen for 5 seconds
            ("status page", "for i in 1 2 3 4 5 6 7 8 9; do ps | grep -v grep | grep rg-status && break; sleep 1; done; ps | grep -v grep | grep rg-status"),
            ("game menus run, if they are in the image", "[ ! -d /opt/frontend ] || echo 'Test Game (U) [!]' | /opt/frontend/frontend names | grep '^Test Game|USA'"),
            ("no network listeners", "! netstat -ltun | grep -E '^(tcp|udp)'"),
            ("a new games drive has ext4, or FAT32 without Samba to share it", "if [ -d /opt/samba ]; then grep ' /games ext4 rw' /proc/mounts && rg-games network && [ $(od -An -tu1 -j 482 -N 1 /dev/vda) = 131 ]; else grep ' /games vfat rw' /proc/mounts && ! rg-games network; fi && [ -d /games/roms/n64 ]"),
            ("a drive that is not new is never formatted", "kill $(cat /run/rg-games.pid); [ $(rg-games state) = handheld ] && ! rg-games format fat32 && rg-games stop && ! rg-games format fat32 && : > /etc/rg-games-new && [ $(rg-games state) = new ] && ! rg-games format && ! rg-games format ntfs && [ -e /etc/rg-games-new ]"),
            ("FAT32 is there for the asking, and says how far it is", "rg-games format fat32 > /tmp/f; r=$?; cat /tmp/f; [ $r = 0 ] && [ \"$(sed -n 1p /tmp/f)\" = 'progress 0' ] && [ \"$(tail -n 1 /tmp/f)\" = 'progress 100' ] && [ $(rg-games state) = missing ] && rg-games prepare && ! rg-games network && [ $(od -An -tu1 -j 482 -N 1 /dev/vda) = 12 ]"),
            ('games drive made and mounted', "grep ' /games vfat rw' /proc/mounts && [ -d /games/roms/n64 ] && [ -d /games/saves/n64 ] && [ ! -e /etc/rg-games-new ] && [ ! -e /etc/rg-games-tried ]"),
            ('games drive fills the card', '[ $(cat /sys/class/block/vda3/start) = 4194304 ] && [ $(cat /sys/class/block/vda3/size) = 4194304 ]'),
            ('unpacked games may use 1/8 of the card', "[ -d /games/cache ] && [ $(rg-cache share) = 8 ] && rg-cache status | grep -x 'limit 536870912'"),
            ('cache share can be changed, not to nonsense', "rg-cache share 16 && rg-cache status | grep -x 'limit 268435456' && ! rg-cache share 3 && [ $(rg-cache share) = 16 ]"),
            ('room without removing anything', 'mkdir -p "/games/cache/psx/Fav (USA)" && dd if=/dev/zero of="/games/cache/psx/Fav (USA)/disc.bin" bs=1M count=60 2>/dev/null && rg-cache played "psx/Fav (USA)" && date -s @$(($(date +%s) + 86400)) >/dev/null && rg-cache played "psx/Fav (USA)" && mkdir -p "/games/cache/psx/Pokémon\'s [!]" && dd if=/dev/zero of="/games/cache/psx/Pokémon\'s [!]/disc.bin" bs=1M count=60 2>/dev/null && rg-cache played "psx/Pokémon\'s [!]" && rg-cache played "psx/Pokémon\'s [!]" && mkdir -p "/games/cache/n64/New" && dd if=/dev/zero of="/games/cache/n64/New/disc.bin" bs=1M count=60 2>/dev/null && rg-cache played n64/New && [ -z "$(rg-cache room 40000000)" ] && cat /games/cache/.plays && [ $(grep -c ^t1 /games/cache/.plays)$(grep -c ^t2 /games/cache/.plays) = 21 ]'),
            ('too large a game removes nothing', "! rg-cache room 900000000 && ! rg-cache room 230000000 'psx/Fav (USA)' && [ $(ls -d /games/cache/*/* | wc -l) = 3 ]"),
            ('a favourite outlasts newer one-off games', 'rg-cache room 80000000 > /tmp/gone; cat /tmp/gone; [ "$(cat /tmp/gone)" = "psx/Pokémon\'s [!]" ] && [ -d "/games/cache/psx/Fav (USA)" ] && [ -d /games/cache/n64/New ] && grep ^b1 /games/cache/.plays'),
            ('a removed game that returns is a favourite', 'mkdir -p "/games/cache/psx/Pokémon\'s [!]" && dd if=/dev/zero of="/games/cache/psx/Pokémon\'s [!]/disc.bin" bs=1M count=60 2>/dev/null && rg-cache played "psx/Pokémon\'s [!]" && cat /games/cache/.plays && grep "^t2.*mon" /games/cache/.plays && ! grep ^b1 /games/cache/.plays && [ $(sed -n "s/^p.//p" /games/cache/.plays) -gt 120000 ]'),
            ('a game named to keep stays', '[ "$(rg-cache room 80000000 "psx/Fav (USA)")" = "psx/Pokémon\'s [!]" ] && [ -d "/games/cache/psx/Fav (USA)" ] && [ -d /games/cache/n64/New ]'),
            ('old favourites go too, in the end', '[ "$(rg-cache room 150000000 n64/New)" = "psx/Fav (USA)" ] && [ $(grep -c ^b2 /games/cache/.plays) = 2 ]'),
            ('damaged play list is survived', "echo 'x\\ty' > /games/cache/.plays; rg-cache played n64/New && grep '^t1.*n64/New' /games/cache/.plays"),
            ('cache tool stays in its folder', "! rg-cache drop ../saves/n64 && ! rg-cache drop n64 && ! rg-cache drop n64/ && ! rg-cache drop 'n64/New/..' && [ -d /games/saves/n64 ] && [ -d /games/cache/n64/New ]"),
            ('half-done unpacking is cleaned up', 'mkdir -p /games/cache/.new/x /games/cache/.old/y && rg-cache clean && [ ! -e /games/cache/.new ] && [ ! -e /games/cache/.old ] && rg-cache drop n64/New && [ ! -e /games/cache/n64/New ] && rm /etc/rg-cache-share'),
            ('a full drive counts too', 'rg-cache share 2; mkdir -p "/games/cache/n64/A" && dd if=/dev/zero of="/games/cache/n64/A/disc.bin" bs=1M count=100 2>/dev/null; f=$(rg-cache status | sed -n \'s/^free //p\'); dd if=/dev/zero of=/games/roms/fill bs=1M count=$((f / 1048576 - 100)) 2>/dev/null; [ "$(rg-cache room 60000000)" = n64/A ]; r=$?; rm -f /games/roms/fill /etc/rg-cache-share; [ $r = 0 ]'),
            ('simulated USB cable', "kill $(cat /run/rg-games.pid); mkdir -p /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0 /tmp/udc/x /tmp/power/usb; echo 1 > /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/removable; echo 'not attached' > /tmp/udc/x/state; echo 0 > /tmp/power/usb/online; RG_UDC=/tmp/udc RG_POWER=/tmp/power rg-games watch >/dev/null 2>&1 & sleep 3; [ $(rg-games state) = handheld ]"),
            ('games drive stays while a game runs', 'echo save > /games/saves/n64/a; sleep 8 < /games/saves/n64 & echo 1 > /tmp/power/usb/online; echo configured > /tmp/udc/x/state; sleep 4; [ $(rg-games state) = handheld ]'),
            ('then the computer gets it', 'for i in 1 2 3 4 5 6 7 8; do [ $(rg-games state) = computer ] && break; sleep 1; done; [ $(rg-games state) = computer ] && grep /dev/vda3 /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/file && ! mountpoint -q /games'),
            ('nothing saved under the drive', '! touch /games/x && ! rg-cache room 1'),
            ('no sleep while the computer has it', "rg-suspend && ! dmesg | grep 'suspend entry'"),
            ('a sleeping computer keeps it', 'echo suspended > /tmp/udc/x/state; sleep 3; [ $(rg-games state) = computer ]'),
            ('eject gives it back', 'echo > /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/file; for i in 1 2 3 4 5 6; do [ $(rg-games state) = handheld ] && break; sleep 1; done; [ $(rg-games state) = handheld ] && sleep 3 && [ $(rg-games state) = handheld ] && grep save /games/saves/n64/a'),
            ('an SSH key on the games drive moves to the boot partition', "echo 'ssh-ed25519 AAAA mine' > /games/authorized_keys; echo 'not attached' > /tmp/udc/x/state; sleep 3; echo configured > /tmp/udc/x/state; for i in 1 2 3 4 5 6; do [ $(rg-games state) = computer ] && break; sleep 1; done; [ $(rg-games state) = computer ] && echo > /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/file; for i in 1 2 3 4 5 6; do [ $(rg-games state) = handheld ] && break; sleep 1; done; sleep 1; [ -d /games/roms ] && [ ! -e /games/authorized_keys ] && rg-keys && grep -x 'ssh-ed25519 AAAA mine' /run/ssh/authorized_keys"),
            ('a second one takes its place at once', "echo 'ssh-ed25519 AAAA other' > /games/authorized_keys; rg-keys take && [ \"$(cat /run/ssh/authorized_keys)\" = 'ssh-ed25519 AAAA other' ] && [ ! -e /games/authorized_keys ] && ! grep rg-keys /proc/mounts"),
            ('a file without a public key does not', "echo '-----BEGIN' > /games/authorized_keys; ! rg-keys take && [ -e /games/authorized_keys ] && rm /games/authorized_keys && rg-keys && grep other /run/ssh/authorized_keys"),
            ('plugging in again shares it, unplugging returns it', "echo 'not attached' > /tmp/udc/x/state; sleep 3; echo configured > /tmp/udc/x/state; for i in 1 2 3 4 5 6; do [ $(rg-games state) = computer ] && break; sleep 1; done; [ $(rg-games state) = computer ] && echo 0 > /tmp/power/usb/online; for i in 1 2 3 4 5 6; do [ $(rg-games state) = handheld ] && break; sleep 1; done; [ $(rg-games state) = handheld ]"),
            ('the handheld keeps it if the menus say so, and shares it again at once', "printf 'setting\\tshare-usb\\t0\\n' > /games/saves/frontend.txt; echo 1 > /tmp/power/usb/online; sleep 4; [ $(rg-games state) = handheld ] && printf 'setting\\tshare-usb\\t1\\n' > /games/saves/frontend.txt; for i in 1 2 3 4 5 6; do [ $(rg-games state) = computer ] && break; sleep 1; done; [ $(rg-games state) = computer ] && echo 0 > /tmp/power/usb/online; for i in 1 2 3 4 5 6; do [ $(rg-games state) = handheld ] && break; sleep 1; done; [ $(rg-games state) = handheld ] && rm /games/saves/frontend.txt"),
            ("system files can be updated and put back", "export RG_UPDATE_ROOT=/tmp/ut; n=/tmp/ut/.update/new; mkdir -p /tmp/ut/etc $n/etc; echo old > /tmp/ut/etc/a; echo new > $n/etc/a; echo new > $n/etc/b; ! rg-update apply && grep old /tmp/ut/etc/a && touch $n/.complete && rg-update apply && grep new /tmp/ut/etc/a && [ -e /tmp/ut/etc/b ] && rg-update undo && grep old /tmp/ut/etc/a && [ ! -e /tmp/ut/etc/b ]; r=$?; unset RG_UPDATE_ROOT; rm -rf /tmp/ut; [ $r = 0 ]"),
            ("the clock is set by the network or by hand", "rg-clock hand && [ -e /etc/rg-clock-by-hand ] && rg-clock connected && ! pidof ntpd && rg-clock auto && [ ! -e /etc/rg-clock-by-hand ] && rg-clock keep && ! rg-clock x"),
            ("ntpd and timeout are there", "ntpd --help 2>&1 | grep -e -q && timeout 1 true && flock -n /run/x true && which devmem hwclock"),
            ("the handheld is described", "rg-about > /tmp/a; cat /tmp/a; grep -E '^memory [0-9]+$' /tmp/a && grep -E '^card [0-9]{9,}$' /tmp/a && grep -E '^free [0-9]{7,}$' /tmp/a && grep -x 'linux 7.4.0-rg34xxsp-4' /tmp/a && grep -x 'system rg34xxsp-linux' /tmp/a && ! grep -E '^(processor|memory-kind|screen)' /tmp/a"),
            ("root login by password locked", "grep '^root:!' /etc/shadow"),
            ("missing hardware is handled", "! rgctl lid && ! rgctl rumble 10 && ! rg-brightness get"),
            ("no kernel oops", "! dmesg | grep -E 'Oops|BUG:|Call trace|WARNING:'"),
        ]:
            rc, out = run(cmd); check(name, rc == 0, out)
        check("the first start says what it is doing", b"Setting up the card..." in log and b"Making the games drive..." in log and
              b"100%" in log and b"leave the handheld switched on" in log)
        # As after writing the system again, and switching off just before the drive was back in the partition table
        run("rg-games stop; echo 1 > /etc/rg-games-tried; dd if=/dev/zero of=/dev/vda bs=1 seek=478 count=16 conv=notrunc 2>/dev/null; sync")
        start = len(log)
        p.stdin.write(b"reboot -f\n"); p.stdin.flush()
        back = bool(until(rb"boot complete", LIMIT)); time.sleep(1)
        rc, out = run("grep save /games/saves/n64/a && [ ! -e /etc/rg-games-tried ] && [ ! -e /etc/rg-games-new ]")
        check("an interrupted first start still brings the games back", back and rc == 0, out)
        check("and says so on the screen", b"Bringing back your games and saves..." in log[start:])
        # A games drive with ext4, also without Samba in the image
        cable = "RG_UDC=/tmp/udc RG_POWER=/tmp/power rg-games watch >/dev/null 2>&1 & echo $! > /run/rg-games.pid"
        for name, cmd in [
            # Without Samba in the image there is nothing to ask
            ("the menus are left to ask about a new drive", "kill $(cat /run/rg-games.pid); rg-games stop; : > /etc/rg-games-new; rg-games prepare; if [ -x /opt/samba/bin/smbd ] && [ -x /opt/frontend/frontend ]; then [ $(rg-games state) = new ]; else grep ' /games vfat rw' /proc/mounts; fi"),
            ("and need no restart after the answer", "rg-games stop; : > /etc/rg-games-new; ! rg-games setup ntfs && [ $(rg-games state) = new ] && rg-games setup ext4 > /tmp/f && [ \"$(tail -n 1 /tmp/f)\" = 'progress 100' ] && grep ' /games ext4 rw' /proc/mounts && [ -d /games/roms/n64 ] && kill -0 $(cat /run/rg-games.pid)"),
            ("asking twice does not format it twice", "echo a > /games/saves/a && rg-games setup fat32 && [ -e /games/saves/a ]"),
            ("a drive with ext4 is used", "kill $(cat /run/rg-games.pid); rg-games stop; : > /etc/rg-games-new; rg-games format ext4 && rg-games prepare && grep ' /games ext4 rw' /proc/mounts && rg-games network && echo save4 > /games/saves/n64/a"),
            ("capitals in names do not matter on it", "echo a > /games/roms/n64/Zelda.z64 && ls /games/roms/N64/zelda.Z64 && rm /games/roms/n64/Zelda.z64"),
            ("Samba knows a name and a password for Windows", "[ ! -d /opt/samba ] || { grep -q '^games:' /opt/samba/users && grep -q '^games:' /etc/passwd; }"),
            ("its folder for unpacked games can have a quota", "chattr -p 1 /games/cache && dmesg | grep 'Quota mode: journalled'"),
            ("it is never handed over as a USB drive", f"mkdir -p /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0 /tmp/udc/x /tmp/power/usb; echo configured > /tmp/udc/x/state; echo 1 > /tmp/power/usb/online; ip addr add 10.34.34.1/24 dev lo; {{ {cable}; }}; sleep 4; [ $(rg-games state) = handheld ] && [ -z \"$(cat /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/file)\" ]"),
            ("but shared over the network link, if Samba is in the image", "[ ! -d /opt/samba ] || { netstat -ltn | grep '10.34.34.1:445 ' && pidof rg-announce && ! rg-games shared; }"),
            ("a connected computer keeps the handheld awake", "[ ! -d /opt/samba ] || { (sleep 3 | nc 10.34.34.1 445 >/dev/null & sleep 1; rg-games shared); }"),
            ("unplugging ends that", "echo 0 > /tmp/power/usb/online; sleep 4; ! netstat -ltn | grep ':445 ' && ! pidof smbd rg-announce"),
            ("so does the switch in the menus", "echo 1 > /tmp/power/usb/online; sleep 3; printf 'setting\\tshare-usb\\t0\\n' > /games/saves/frontend.txt; sleep 4; ! pidof smbd rg-announce; r=$?; rm /games/saves/frontend.txt; sleep 3; [ $r = 0 ]"),
            ("it can be unmounted while it is shared", "[ ! -d /opt/samba ] || pidof smbd && kill $(cat /run/rg-games.pid) && rg-games stop && ! mountpoint -q /games"),
        ]:
            rc, out = run(cmd); check(name, rc == 0, out)
        # Writing the system again must not take it for an empty card and format it
        run("dd if=/dev/zero of=/dev/vda bs=1 seek=478 count=16 conv=notrunc 2>/dev/null; sync")
        p.stdin.write(b"reboot -f\n"); p.stdin.flush()
        back = bool(until(rb"boot complete", LIMIT)); time.sleep(1)
        rc, out = run("grep save4 /games/saves/n64/a && grep ' /games ext4 ' /proc/mounts && [ $(od -An -tu1 -j 482 -N 1 /dev/vda) = 131 ]")
        check("after writing the system again, a drive with ext4 is still there", back and rc == 0, out)
        # press the virtual power button through QEMU's monitor (Ctrl-A c)
        p.stdin.write(b"\x01csystem_powerdown\n\x01c"); p.stdin.flush()
        check("power key shuts down cleanly", bool(until(rb"Power down|reboot: ", 15)), log.decode(errors="replace"))
finally:
    p.kill()
    open(os.path.join(sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "../build/out"), "qemu.log"), "wb").write(log)
sys.exit(bool(bad))

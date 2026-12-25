#!/usr/bin/env python3
"""Boot the image with test-qemu.sh, run checks on its console, power off. Exit 0 if all pass.
   tests/test-qemu.py DIR"""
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
def run(cmd, secs=10):
    p.stdin.write(f"{cmd}; echo RC=$?=\n".encode()); p.stdin.flush()
    s = len(log); m = until(rb"RC=(\d+)=", secs)
    return (int(m[1]) if m else -1), log[s:].decode(errors="replace")
bad = 0
def check(name, ok, detail=""):
    global bad; bad += not ok
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else "\n" + detail[-1500:]))
try:
    ok = until(rb"boot complete", 80); check("boots to userland", bool(ok), log.decode(errors="replace"))
    if ok:
        time.sleep(1)
        for name, cmd in [
            ("kernel is 7.4", "uname -r | grep -x 7.4.0-rg34xxsp"),
            ("root is ext4, read-write", "grep -E '^/dev/[^ ]+ / ext4 rw' /proc/mounts && touch /root/t"),
            ("mounts", "mountpoint -q /run && mountpoint -q /tmp && mountpoint -q /dev/pts && mountpoint -q /sys/kernel/config"),
            ("PID 1 is busybox init", "readlink /proc/1/exe | grep busybox"),
            ("hostname", "[ $(hostname) = rg34xxsp ]"),
            ("mdev daemon running", "pidof mdev"),
            ("gamepad driver loads", "modprobe rocknix-singleadc-joypad && lsmod | grep rocknix"),
            ("bluetooth module loads", "modprobe hci_uart && lsmod | grep hci_uart"),
            ("modules load by hardware ID", "modprobe -r hci_uart; modprobe -b 'of:NbluetoothT(null)Crealtek,rtl8821cs-btCrealtek,rtl8723bs-bt' && lsmod | grep hci_uart"),
            ("wpa_supplicant runs", "wpa_supplicant -v | grep 'v2.12.2' && wpa_cli -v | grep 'v2.12.2'"),
            ("Wi-Fi password is stored privately", "printf 'pass \"word\" 1\\n' | rg-wifi join 'My Net' 2>&1 | grep 'no Wi-Fi device' && grep -x 'ssid=4d79204e6574' /etc/wpa_supplicant.conf && grep -xF 'psk=\"pass \"word\" 1\"' /etc/wpa_supplicant.conf && [ $(stat -c %a /etc/wpa_supplicant.conf) = 600 ]"),
            ("USB console is run by init", "pidof -x rg-console || pidof rg-console || ps | grep -v grep | grep rg-console"),
            ("SSH server answers", "mkdir -p /etc/dropbear; dropbear -R -p 127.0.0.1:2222 -P /run/t.pid; sleep 1; (sleep 1) | nc 127.0.0.1 2222 | head -n 1 > /tmp/b; kill $(cat /run/t.pid); grep SSH-2.0-dropbear /tmp/b"),
            ("SSH key file is private", "[ $(stat -c %a /root)$(stat -c %a /root/.ssh)$(stat -c %a /root/.ssh/authorized_keys) = 700700600 ] && [ $(stat -c %u /root/.ssh/authorized_keys) = 0 ]"),
            ("short Wi-Fi password refused", "! echo short | rg-wifi join x"),
            ("no Wi-Fi region data error", "! dmesg | grep 'failed to load regulatory.db'"),
            ("tone without a sound card", "! rgctl tone 50"),
            ("panel driver built in", "ls /sys/bus/spi/drivers | grep -i panel"),
            ("acpid running (power key)", "pidof acpid"),
            ("status page", "pidof rg-status || ps | grep -v grep | grep rg-status"),
            ("no network listeners", "! netstat -ltun | grep -E '^(tcp|udp)'"),
            ('games drive made and mounted', "grep ' /games vfat rw' /proc/mounts && [ -d /games/roms/n64 ] && [ -d /games/saves/n64 ] && [ ! -e /etc/rg-games-new ] && [ ! -e /etc/rg-games-tried ]"),
            ('games drive fills the card', '[ $(cat /sys/class/block/vda3/start) = 4194304 ] && [ $(cat /sys/class/block/vda3/size) = 4194304 ]'),
            ('simulated USB cable', "kill $(cat /run/rg-games.pid); mkdir -p /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0 /tmp/udc/x /tmp/power/usb; echo 1 > /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/removable; echo 'not attached' > /tmp/udc/x/state; echo 0 > /tmp/power/usb/online; RG_UDC=/tmp/udc RG_POWER=/tmp/power rg-games watch >/dev/null 2>&1 & sleep 3; [ $(rg-games state) = handheld ]"),
            ('games drive stays while a game runs', 'echo save > /games/saves/n64/a; sleep 8 < /games/saves/n64 & echo 1 > /tmp/power/usb/online; echo configured > /tmp/udc/x/state; sleep 4; [ $(rg-games state) = handheld ]'),
            ('then the computer gets it', 'for i in 1 2 3 4 5 6 7 8; do [ $(rg-games state) = computer ] && break; sleep 1; done; [ $(rg-games state) = computer ] && grep /dev/vda3 /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/file && ! mountpoint -q /games'),
            ('nothing saved under the drive', '! touch /games/x'),
            ('no sleep while the computer has it', "rg-suspend && ! dmesg | grep 'suspend entry'"),
            ('a sleeping computer keeps it', 'echo suspended > /tmp/udc/x/state; sleep 3; [ $(rg-games state) = computer ]'),
            ('eject gives it back', 'echo > /sys/kernel/config/usb_gadget/rg34xxsp/functions/mass_storage.0/lun.0/file; for i in 1 2 3 4 5 6; do [ $(rg-games state) = handheld ] && break; sleep 1; done; [ $(rg-games state) = handheld ] && sleep 3 && [ $(rg-games state) = handheld ] && grep save /games/saves/n64/a'),
            ('plugging in again shares it, unplugging returns it', "echo 'not attached' > /tmp/udc/x/state; sleep 3; echo configured > /tmp/udc/x/state; for i in 1 2 3 4 5 6; do [ $(rg-games state) = computer ] && break; sleep 1; done; [ $(rg-games state) = computer ] && echo 0 > /tmp/power/usb/online; for i in 1 2 3 4 5 6; do [ $(rg-games state) = handheld ] && break; sleep 1; done; [ $(rg-games state) = handheld ]"),
            ("root login by password locked", "grep '^root:!' /etc/shadow"),
            ("missing hardware is handled", "! rgctl lid && ! rgctl rumble 10 && ! rg-brightness get"),
            ("no kernel oops", "! dmesg | grep -E 'Oops|BUG:|Call trace|WARNING:'"),
        ]:
            rc, out = run(cmd, 25); check(name, rc == 0, out)
        # press the virtual power button through QEMU's monitor (Ctrl-A c)
        p.stdin.write(b"\x01csystem_powerdown\n\x01c"); p.stdin.flush()
        check("power key shuts down cleanly", bool(until(rb"Power down|reboot: ", 15)), log.decode(errors="replace"))
finally:
    p.kill()
    open(os.path.join(sys.argv[1] if len(sys.argv) > 1 else ".", "qemu.log"), "wb").write(log)
sys.exit(bool(bad))

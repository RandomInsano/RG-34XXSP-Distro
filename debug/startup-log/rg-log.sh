# Runs beside the normal system: rewrites rg-log.txt at a few points after startup.
export PATH=/sbin:/usr/sbin:/bin:/usr/bin
show() { echo; echo "== $*"; "$@" 2>&1; }
files() { for f in "$@"; do [ -f "$f" ] && echo "$f: $(head -c 600 "$f" 2>/dev/null | tr '\n' ' ')"; done; }
for wait in 8 12 25 45 60; do
	sleep $wait
	mountpoint -q /sys/kernel/debug || mount -t debugfs debugfs /sys/kernel/debug
	{
		echo "== rg-log, uptime $(cat /proc/uptime)"
		files /proc/cmdline /proc/device-tree/model /proc/device-tree/rocknix-dt-id
		echo; echo "== display"
		files /sys/class/drm/*/status /sys/class/drm/*/enabled /sys/class/drm/*/dpms /sys/class/drm/*/modes
		files /sys/class/backlight/*/brightness /sys/class/backlight/*/actual_brightness /sys/class/backlight/*/max_brightness /sys/class/backlight/*/bl_power
		files /sys/class/graphics/fb0/name /sys/class/graphics/fb0/virtual_size /sys/class/vtconsole/*/name /sys/class/vtconsole/*/bind
		show ls -l /sys/bus/spi/devices /sys/bus/spi/drivers
		for d in /sys/kernel/debug/dri/*/state; do show cat "$d"; done
		show cat /sys/kernel/debug/devices_deferred
		for d in $(find /sys/kernel/debug -name "*display-id" 2>/dev/null); do show cat "$d"; done
		show cat /sys/kernel/debug/pwm
		echo; echo "== usb"
		files /sys/class/udc/*/state /sys/class/udc/*/current_speed /sys/kernel/config/usb_gadget/*/UDC /sys/class/extcon/*/state
		files /sys/class/power_supply/*/online /sys/class/power_supply/*/status /sys/class/power_supply/*/capacity
		show cat /sys/kernel/debug/gpio
		show cat /sys/kernel/debug/regulator/regulator_summary
		show cat /proc/bus/input/devices
		show ps
		show lsmod
		show dmesg
	} > /mnt/rg-log.new 2>&1
	mv /mnt/rg-log.new /mnt/rg-log.txt
	sync
done
umount /mnt

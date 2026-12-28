# Bluetooth

A self-contained `bluetooth/` folder with [BlueZ](https://www.bluez.org), [BlueALSA](https://github.com/arkq/bluez-alsa) and a private D-Bus, all from Ubuntu, and `rg-bt`, which runs them.

In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out`: `build.sh deps`, `build`, `bundle`. The main [README](../../README.md#build-an-image) has the commands.

- Pairing asks for no number: most headphones and controllers cannot show one. The handheld only accepts the device that you chose, and only while you pair it.
- The keys of paired devices are in `/var/lib/bluetooth`, readable by root only.
- Headphones play what the games play, with the SBC codec, and have a volume of their own. The volume buttons change it while they are connected. Their microphone is not used.
- The handheld sets the pace of every link (`lead_links` in `rg-bt.c`). When a speaker set its own, the sound popped as soon as a controller was connected too.
- SNES and PlayStation games for three or four players need a multitap, which is not set up yet.

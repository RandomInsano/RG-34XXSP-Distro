# rg34xxsp-linux

A small Linux distribution for the Anbernic RG34XX SP: Linux 7.4, U-Boot 2026.01, TF-A 2.12 and a static BusyBox 1.38 userland.

**Built on [ROCKNIX](https://github.com/ROCKNIX/distribution).** Every kernel patch here comes from ROCKNIX, as do the gamepad driver, panel data, base kernel config, and U-Boot and TF-A patches. Thank you to its team and contributors. This is a separate project, not affiliated with or endorsed by ROCKNIX; please report problems here, not to them. See [Credits](#credits).

## Where the hardware support comes from

- **Knulli** (`knulli-linux` 57afa662): the hardware reference. Its H700 drivers are prebuilt modules for Linux 4.9.170 and cannot load on another kernel, so none are copied. Its stock bootloader and device tree supplied the memory type (LPDDR4, 672 MHz), and its scripts supplied the lid, rumble and backlight behaviour that `rgctl`, `rg-suspend` and `rg-brightness` reimplement on standard interfaces.
- **ROCKNIX** (`distribution` 6e1b1bf4): the working drivers for current kernels. Display, PWM backlight, panel data, gamepad, suspend and clock patches, written for 7.3.5 and carried to 7.4 here. Two needed rebasing: 0127 (SDIO Wi-Fi) and 0161 (display suspend).
- **Mainline**: Mali G31 (panfrost), RTL8821CS Wi-Fi (rtw88) and Bluetooth, AXP717 power, audio codec, SD, USB.

## Build

On Debian or Ubuntu:

    ./build.sh deps    # once, uses sudo
    ./build.sh         # -> ~/rg34xxsp-work/out/rg34xxsp.img
    ./tests/test-qemu.py ~/rg34xxsp-work/out   # needs qemu-system-aarch64

To log in over SSH, put your public key in `local/authorized_keys` before building.

GitHub Actions (`.github/workflows/build.yml`) does the same in an Ubuntu 26.04 arm64 container on every push and keeps the image as a build artifact. For SSH access to those images, set a repository variable `SSH_AUTHORIZED_KEYS` to your public key.

The test boots the kernel and userland in a virtual machine and presses its power button. It also makes the games drive and hands it over with a simulated cable. It cannot test the handheld's own hardware.

## Layout

| Folder | What it holds |
|---|---|
| `kernel/` | Linux config, patches and the panel data built into it |
| `bootloader/` | U-Boot and TF-A configs and patches, and the boot menu (`extlinux/`) |
| `userland/` | Build settings for BusyBox, wpa_supplicant and Dropbear; `mupen64plus/` is an experiment, not in the image yet |
| `tools/` | Our own compiled programs, one folder each |
| `rootfs/overlay/` | Files copied as they are onto the root filesystem, including our `rg-*` scripts |
| `tests/` | QEMU checks |
| `debug/startup-log/` | Optional boot logger |
| `local/`, `image/` | Your SSH key and built images; git ignores both |

`build.sh` builds everything; `sources.txt` pins each download by checksum.

## Use

Write the image to a spare SD card and put it in the first slot. The original card is not touched.

- **Blank or garbled screen:** there are two LCD revisions. Edit `extlinux/extlinux.conf` on the card's first partition and change `default panel-v1` to `panel-v2`.
- **Games and saves:** plug USB-C into a computer and the drive `RG34GAMES` appears, with `roms/` and `saves/`. **Eject it before unplugging**, as with any USB drive. Only one side can use it at a time:
  - The computer has it from plugging in until you eject it or unplug. Then it is back on the handheld, as `/games`. To hand it over again, unplug and plug in.
  - While a game runs, the handheld keeps it; it appears on the computer when the game ends.
  - While the computer has it, closing the lid does not sleep.
- **The games partition** is made at the first start, which restarts once. It is FAT32 (files up to 4 GB) and takes everything after the card's first 2 GiB. Writing a new image to the card keeps it, but not anything else, such as `/root`. Keep a copy of your saves anyway.
- **Shell:** plug USB-C into a computer and run `ssh root@10.34.34.1`. It is a USB network link (CDC-NCM); the computer gets its address from the handheld. Keys only, from `local/authorized_keys` when the image was built (git ignores it), and SSH listens only on the USB link. Copy files with `scp -O` (there is no SFTP server). A new card makes a new host key, so clear the old one with `ssh-keygen -R 10.34.34.1`.
- **Serial port:** an image built without an SSH key has a serial port on the cable in place of the network, root without a password. The USB controller has 4 IN endpoints, too few for drive, network and serial port together. **Development setup: lock this down before giving a card to anyone.** USB keyboards do not work for now: the port is fixed to device mode (`dr_mode`, patch 0036).
- **Startup log:** `debug/startup-log/` holds a small initramfs that saves the kernel log and display state to `rg-log.txt` on the card's first partition. Copy it there as `rg-log.cpio.gz` and add `initrd /rg-log.cpio.gz` to each entry in `extlinux.conf`.
- **Video decoder:** kept off the IOMMU, because on 7.4 that blacks out the display (patch 0036).
- **Keys:** power shuts down, closing the lid sleeps, the volume keys change volume.
- **Wi-Fi:** `rg-wifi scan`, then `rg-wifi join "Network name"`; it asks for the password (WPA2 or WPA3) and reconnects at every start. One network is saved, in plain text, in `/etc/wpa_supplicant.conf`, readable by root only. `rg-wifi forget` removes it. Power saving is switched off: with it on, the RTL8821CS stops passing data on 2.4 GHz after some seconds.
- `rgctl input` prints button events, `rgctl rumble 500` tests the motor, `rgctl tone` plays left, right, then both speakers, `rgctl mixer` lists audio controls. The volume is remembered at shutdown.

## Nintendo 64 (experiment)

`userland/mupen64plus/` builds a self-contained `n64/` folder with Mupen64Plus, its GLideN64 and Rice graphics plugins, and a small Mesa. In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out`: `build.sh deps`, `build.sh sources`, `build.sh build`, then `mesa.sh deps`, `source_`, `tools`, `driver`, then `build.sh bundle`. Unpack it in `/opt` on the handheld and run `/opt/n64/n64 [gliden64|rice] /games/roms/n64/ROM`. The Menu button exits. Saves go to `/games/saves/n64`; ones from before the games drive are copied there at the next start of a game.

GLideN64 is the default: it draws more accurately than Rice and is faster in every scene compared. Pictures per second with the speed limit off, off-screen:

| Scene | Needed for real time | Now | Before the texture and shader round | Rice |
|---|---|---|---|---|
| Perfect Dark, first mission | 14.9 | 32.8 | 31.8 | 26.4 |
| Perfect Dark, intro | not measured | 171.7 | 89.5 | not measured |
| Conker's Bad Fur Day, inn in the rain | 14.7 | 19.9 | 19.6 | 18.4 |
| Zelda: Ocarina of Time, title ride | about 20 | 54.6 | 48.7 | not measured |
| Harvest Moon 64, intro | not measured | 158.7 | 140.8 | not measured |

Zelda's Kokiri Forest reached 54.7 (Rice: 38.5) before that round and has not been measured since.

What made the difference:

- Settings in the launcher: `ThreadedVideo`, `EnableFragmentDepthWrite=False`, `EnableLegacyBlending`, `EnableInaccurateTextureCoordinates` (edges move by less than a pixel) and, on the real screen, `BufferSwapMode=1`. Give on/off settings as `True` or `False`: Mupen64Plus ignores `=1`.
- `patches/gliden64-speed.py` and a compiler profile recorded from gameplay (`profile.tgz`, made by `train.sh`): 12% in Conker's inn, 1% in Perfect Dark.
- `patches/core-skip-repeat-checks.py`: 4% in Conker's inn, nothing in Perfect Dark.
- `patches/gliden64-hardware-filter.py`: the graphics chip smooths textures itself, with one read instead of four and a calculation. Same pictures. In Perfect Dark's first mission on the screen, the chip's load fell from 46% to 23%.

Against gaps in the sound: `patches/core-sound-sets-pace.py` and a larger sound buffer (`PRIMARY_BUFFER_TARGET=4096`).

Against freezes: compiling a new shader stops the game for about 70 ms. `patches/gliden64-keep-shaders.py` compiles every shader a game is known to need before it starts, and saves the list whenever one is added (in `/root/.n64/.cache`), so switching the handheld off loses nothing. `shaders/` holds lists for the four games above, collected from their intros and a few scenes; they are named after a hash of the game's internal name. To improve one, play the game and copy its `.keys` file from `/root/.n64/.cache/mupen64plus/shaders`. Other games, and scenes not in a list, still freeze once per new shader. The first start of a game takes up to about 3 seconds longer, later ones up to about 0.6.

When comparing speeds, add `--set Core[RandomizeInterrupt]=False`. Otherwise every run plays a little differently, and the same frame numbers show different scenes.

`userland/gopher64/` holds patches for Gopher64 and Mesa's Vulkan driver. It runs and draws correctly, but at roughly a sixth to a half of real speed in most of what was tested, so it is set aside. The launcher and `vulkan.sh` there were not finished.

## Credits

From [ROCKNIX](https://github.com/ROCKNIX/distribution) at commit [6e1b1bf4](https://github.com/ROCKNIX/distribution/tree/6e1b1bf4d3a413e18fae91e67d3636fca4590d3c):

| Here | What it is |
|---|---|
| `kernel/patches/` 0001 to 0035 | ROCKNIX's patches, carried to Linux 7.4. Only 0127 and 0161 needed rebasing |
| `kernel/patches/` 0036 | Two ROCKNIX device trees, plus our Makefile entries, video decoder and USB changes |
| `kernel/configs/linux-rocknix-h700.config` | Unmodified; our changes are in `linux.fragment` |
| `kernel/firmware/panels/` | Unmodified panel data. We have not found a stated licence for these two files |
| `bootloader/uboot/`, `bootloader/atf/patches/` | Unmodified patches and U-Boot configs |
| [`rocknix-joypad`](https://github.com/ROCKNIX/rocknix-joypad) | Gamepad driver, downloaded during the build |

The kernel patches are the work of Philippe Simons, Jernej Skrabec, Ryan Walklin, Chris Morgan, Richard Genoud, James Hilliard, Hironori KIKUCHI, Jacob Cook, Kailash (kailashrs), Ilya Titov, Arun Iyengar, tiopex, brooksytech, spycat88 and the ROCKNIX team. Some were written for the mainline kernel and collected by ROCKNIX. Each patch file names its author, links to the original and says what changed here. Keep those headers when regenerating patches.

The suspend code that TF-A loads is [`h700-suspend-stub`](https://github.com/MagnominusGit/h700-suspend-stub) (GPL-2.0-or-later), also downloaded during the build.

## Not included yet

- BlueZ: the Bluetooth driver loads, but there is no tool to pair a device yet.
- Business (802.1X) Wi-Fi networks.
- Emulators, Mesa and any graphical interface.

Licences: GPL for the kernel, U-Boot and BusyBox parts (the GPL-2.0 text is in `LICENSES/GPL-2.0.txt`); BSD for wpa_supplicant; LGPL-2.1 for libnl; Apache-2.0 for OpenSSL; BSD-3-Clause for TF-A; Realtek firmware under its linux-firmware licence.

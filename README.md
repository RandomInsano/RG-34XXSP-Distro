# rg34xxsp-linux

A small Linux distribution for the Anbernic RG34XX SP: Linux 7.4, U-Boot 2026.01, TF-A 2.12 and a static BusyBox 1.38 userland.

**Built on [ROCKNIX](https://github.com/ROCKNIX/distribution).** Nearly every kernel patch here comes from ROCKNIX, as do the gamepad driver, panel data, base kernel config, and the first U-Boot and TF-A patches. Thank you to its team and contributors. This is a separate project, not affiliated with or endorsed by ROCKNIX; please report problems here, not to them. See [Credits](#credits).

## Where the hardware support comes from

- **Knulli** (`knulli-linux` 57afa662): the hardware reference. Its H700 drivers are prebuilt modules for Linux 4.9.170 and cannot load on another kernel, so none are copied. Its stock bootloader and device tree supplied the memory type (LPDDR4, 672 MHz), and its scripts supplied the lid, rumble and backlight behaviour that `rgctl`, `rg-suspend` and `rg-brightness` reimplement on standard interfaces.
- **ROCKNIX** (`distribution` 6e1b1bf4): the working drivers for current kernels. Display, PWM backlight, panel data, gamepad, suspend and clock patches, written for 7.3.5 and carried to 7.4 here. Two needed rebasing: 0127 (SDIO Wi-Fi) and 0161 (display suspend).
- **Mainline**: Mali G31 (panfrost), RTL8821CS Wi-Fi (rtw88) and Bluetooth, AXP717 power, audio codec, SD, USB.

## Build

On Debian or Ubuntu:

    ./build.sh deps    # once, uses sudo
    ./build.sh         # -> ~/rg34xxsp-work/out/rg34xxsp.img, the one image for every RG34XX SP
    ./tests/test-qemu.py ~/rg34xxsp-work/out   # needs qemu-system-aarch64

To log in over SSH, put your public key in `local/authorized_keys` before building.

GitHub Actions (`.github/workflows/build.yml`) does the same in an Ubuntu 26.04 arm64 container on every push and keeps the image as a build artifact. For SSH access to those images, set a repository variable `SSH_AUTHORIZED_KEYS` to your public key.

The test boots the kernel and userland in a virtual machine and presses its power button. It also makes the games drive and hands it over with a simulated cable. It cannot test the handheld's own hardware.

**Not tried yet:** the boot loader exactly as `build.sh` makes it. The handhelds here run an earlier build with the memory voltage changed by hand, and its first stage, which sets up the memory, differs. If a new build stays black, start from another card.

## Layout

| Folder | What it holds |
|---|---|
| `kernel/` | Linux config, patches and the panel data built into it |
| `bootloader/` | U-Boot and TF-A configs and patches, and the boot menu (`extlinux/`) |
| `userland/` | Build settings for BusyBox, wpa_supplicant and Dropbear. Built apart: `frontend/` (game menus and emulators), `mupen64plus/` and `bluetooth/`. `gopher64/` is set aside |
| `tools/` | Our own compiled programs, one folder each, and scripts for a computer, such as `update-handheld.sh` |
| `rootfs/overlay/` | Files copied as they are onto the root filesystem, including our `rg-*` scripts |
| `tests/` | The image in QEMU, the game checker and the box art cache |
| `debug/` | Optional recorders: `startup-log/` for starts, `hang-log/` for hangs |
| `local/`, `image/` | Your SSH key and built images; git ignores both |

`build.sh` builds everything; `sources.txt` pins each download by checksum.

## Use

Write the image to a spare SD card and put it in the first slot. The original card is not touched. There is one image, `rg34xxsp.img`, for every RG34XX SP: at the start, the handheld finds out which memory and LCD it has.

- **Memory:** the first units have 2 GB of LPDDR4, those made since 2026 have LPDDR3, 1 GB or less. The very first start on a handheld can take some seconds longer with a black screen, as it may try the wrong kind first and restart; the handheld then remembers. Should it switch off instead, unplug USB and press power again.
- **LCD:** there are two revisions, and the boot loader asks the LCD which one it is. If the picture is blank or garbled all the same, edit `extlinux/extlinux.conf` on the card's first partition and change `default panel-auto` to `panel-v1` or `panel-v2`.
- **Games and saves:** plug USB-C into a computer and the drive `RG34GAMES` appears, with `roms/`, `saves/` and `cache/`. **Eject it before unplugging**, as with any USB drive. Only one side can use it at a time:
  - The computer has it from plugging in until you eject it or unplug. Then it is back on the handheld, as `/games`. To hand it over again, unplug and plug in.
  - While a game runs, the handheld keeps it; it appears on the computer when the game ends.
  - While the computer has it, closing the lid does not sleep.
- **The games partition** is made at the first start, which restarts once and says so on the screen. If it is switched off halfway, the next start goes on with it. It is FAT32 (files up to 4 GB) and takes everything after the card's first 2 GiB. Writing a new image to the card keeps it, but not anything else, such as `/root`. Keep a copy of your saves anyway.
- **Unpacked games** go in `/games/cache`, which may use 1/8 of the whole card. `rg-cache share 4` makes that 1/4 (2, 4, 8 or 16). FAT32 has no quotas, so whatever unpacks a game has to call `rg-cache room BYTES` first. That removes games when space runs out, chosen as in ZFS's ARC, so favourites outlast games played once. The [game menus](#game-menus) do that, and have a setting for the share.
- **Shell:** plug USB-C into a computer and run `ssh root@10.34.34.1`. It is a USB network link (CDC-NCM); the computer gets its address from the handheld. Keys only, from `local/authorized_keys` when the image was built (git ignores it), and SSH listens only on the USB link. Copy files with `scp -O` (there is no SFTP server). A new card makes a new host key, so clear the old one with `ssh-keygen -R 10.34.34.1`.
- **Serial port:** an image built without an SSH key has a serial port on the cable in place of the network, root without a password. The USB controller has 4 IN endpoints, too few for drive, network and serial port together. **Development setup: lock this down before giving a card to anyone.** USB keyboards do not work for now: the port is fixed to device mode (`dr_mode`, patch 0036).
- **Startup log:** `debug/startup-log/` holds a small initramfs that saves the kernel log and display state to `rg-log.txt` on the card's first partition. Copy it there as `rg-log.cpio.gz` and add `initrd /rg-log.cpio.gz` to each entry in `extlinux.conf`.
- **Video decoder:** kept off the IOMMU, because on 7.4 that blacks out the display (patch 0036).
- **Keys:** closing the lid sleeps, the volume keys change volume. Power opens a menu to sleep, hibernate or shut down; without the game menus it shuts down. Hibernating switches off too, but the next start goes back to where you were.
- **Clock:** set over Wi-Fi from `pool.ntp.org` each time it connects, or by hand: in the menus under Y, then Date and time, which also has the time zone. `rg-clock hand` and `rg-clock auto` switch between the two.
- **Wi-Fi:** in the menus: Y, then Wi-Fi. Or over SSH: `rg-wifi scan`, then `rg-wifi join "Network name"`; it asks for the password (WPA2 or WPA3) and reconnects at every start. Every network that was joined is saved, in plain text, in `/etc/wifi`, readable by root only. `rg-wifi forget "Network name"` removes one, `rg-wifi forget` all of them. Power saving is switched off: with it on, the RTL8821CS stops passing data on 2.4 GHz after some seconds.
- **Bluetooth:** in the menus: Y, then Bluetooth, for headphones, speakers and up to four controllers. Or over SSH: `rg-bluetooth look`, `rg-bluetooth state` for what it found, then `rg-bluetooth pair ADDRESS`. What is paired connects again when it is turned on. The radio only runs while something is paired or you look for devices. Tried on the handheld with a JBL Flip 6 speaker and an 8BitDo SN30 Pro controller; the rest was only tested between two emulated handhelds. See [Bluetooth](#bluetooth).
- `rgctl input` prints button events, `rgctl rumble 500` tests the motor, `rgctl tone` plays left, right, then both speakers, `rgctl mixer` lists audio controls. The volume is remembered at shutdown.

## Update the handheld

    tools/update-handheld.sh           # over the USB cable
    tools/update-handheld.sh --undo    # back to before the last update

This installs the files in `rootfs/overlay/`, the game menus and the Bluetooth settings without writing the card again. Games, saves, settings, paired devices and the Wi-Fi password stay. The Bluetooth service goes along when `BLUETOOTH` names the folder that [its build](#bluetooth) made: do that when `userland/bluetooth/*.c` changed, as the menus and the service have to match. The kernel, BusyBox and the emulators take a full build and a new image. On the handheld itself, `rg-update undo` goes back too. The menus must be there already: `/opt/frontend` from an earlier image.

## Game menus

**New, written again in Rust.** The earlier version in C is in the git history, up to commit e413575.

It is the program for the built-in screen: pick a console, pick a game, play. It has 15 [libretro](https://www.libretro.com) emulators and runs Nintendo 64 games with the Mupen64Plus described below, if that is installed. It is not in an image unless you build it first.

| Folder in `roms/` | Console | Emulators, the first is the default |
|---|---|---|
| `nes` | NES | FCEUmm |
| `snes` | Super Nintendo | Snes9x 2010, Snes9x |
| `n64` | Nintendo 64 | Mupen64Plus with GLideN64 or Rice |
| `gb`, `gbc` | Game Boy, Game Boy Color | Gambatte, mGBA |
| `gba` | Game Boy Advance | gpSP, mGBA |
| `vb` | Virtual Boy | Beetle VB |
| `sms`, `gen` | Master System, Genesis | Genesis Plus GX, PicoDrive |
| `gg` | Game Gear | Genesis Plus GX |
| `scd` | Sega CD | Genesis Plus GX, PicoDrive. Needs `bios_CD_U.bin` |
| `32x` | Sega 32X | PicoDrive |
| `psx` | PlayStation | PCSX ReARMed. Better with `scph5501.bin` |
| `tg16` | TurboGrafx-16 | Beetle PCE Fast |
| `a26` | Atari 2600 | Stella 2014 |
| `lynx` | Atari Lynx | Handy. Needs `lynxboot.img` |
| `ngpc` | Neo Geo Pocket Color | Beetle NeoPop |
| `ws` | WonderSwan | Beetle Cygne |

- **Games** can be zip, 7z or rar archives, or not packed. An archive may hold many versions of a game: names from GoodTools, No-Intro and Redump are read, one version is suggested and the others can be chosen. Archived games are unpacked into `cache/` first, and the least useful ones are removed when it is full. For PlayStation and Sega CD, discs are unpacked one at a time.
- **BIOS files** go in `bios/` on the games drive.
- **Menu** during a game: save state, load state, quit. Saves are in `saves/CONSOLE/GAME/`. The games' own saves are written every 10 seconds and when you quit. Save states only load in the emulator and version that made them. Nintendo 64 games write their own saves to `saves/n64/` themselves.
- **Box art** comes from [libretro-thumbnails](https://github.com/libretro-thumbnails) on GitHub when Wi-Fi is on. That tells GitHub which games you have, and the connection's certificate is not checked (BusyBox cannot). To turn it off: Y, "Download box art over Wi-Fi". Games on the screen come first, the others follow one a second. To ask GitHub only once for each picture, run `tools/art-cache.py FOLDER --listen 0.0.0.0` on a computer and add the line `setting`, `cover-cache`, `http://ADDRESS:8034` to `saves/frontend.txt`, with tabs between the three, while the menus are not running.
- **Dates** of save states are missing while the handheld's clock is wrong: they are numbered instead.
- There is no arcade or Nintendo DS yet.

**Build and test:** see [`userland/frontend/BUILD.md`](userland/frontend/BUILD.md). Put the resulting `frontend/` in `~/rg34xxsp-work/out/` before `./build.sh image`, or in `/opt` on the handheld; the same goes for `n64/` and `bluetooth/`. GitHub Actions checks the code of the menus, but builds neither.

**Licences:** the menus themselves are MIT or Apache-2.0. Snes9x, Snes9x 2010, Genesis Plus GX and PicoDrive may not be sold or used commercially, so neither may an image that contains them. The others are free software, mostly GPL-2.0. Their repositories are listed in `build.sh`.

## Nintendo 64 (experiment)

`userland/mupen64plus/` builds a self-contained `n64/` folder with Mupen64Plus, its GLideN64 and Rice graphics plugins, and a small Mesa. In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out`: `build.sh deps`, `build.sh sources`, `build.sh build`, then `mesa.sh deps`, `source_`, `tools`, `driver`, then `build.sh bundle`. Unpack it in `/opt` on the handheld and run `/opt/n64/n64 [gliden64|rice] /games/roms/n64/ROM`. The Menu button exits. The [game menus](#game-menus) do not use this launcher but load the same files, with the same settings (`userland/frontend/src/sys/nintendo64/settings.rs`): change both. Saves go to `/games/saves/n64`; ones from before the games drive are copied there at the next start of a game.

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

Against freezes: compiling a new shader takes about 70 ms, and it used to stop the game.

- `patches/gliden64-keep-shaders.py` compiles every shader a game is known to need before it starts, and saves the list whenever one is added (in `/root/.n64/.cache`), so switching the handheld off loses nothing. `shaders/` holds lists for the four games above, collected from their intros and a few scenes; they are named after a hash of the game's internal name. To improve one, play the game and copy its `.keys` file from `/root/.n64/.cache/mupen64plus/shaders`.
- `patches/gliden64-shader-threads.py` compiles on all four cores at start: 1.3 s for Zelda's 57 shaders the first time (4.7 s before) and 0.2 s after that (1.0 s before) while Mesa's shader cache was on. It is off now, so every start is like the first: with only some of a game's shaders in the cache, Mesa crashed. During play it compiles in the background, and whatever needs the new shader stays invisible until it is ready, usually for less than 0.1 s. To make the game wait instead, change `AsyncShaderCompilation=True` to `False` in the `n64` launcher.

`patches/core-graphics-thread.py` prepares each picture on a CPU core of its own while the game goes on, as the N64 did. The launcher turns it on for GLideN64 with `Core[GraphicsThread]=8500`: how long, in microseconds, the game believes drawing takes. If a game misbehaves, try it with `n64 ROM --set 'Core[GraphicsThread]=0'`, which turns it off. Off-screen it made Conker's Bad Fur Day 4 to 35% faster (mostly 10 to 25%) and Zelda 4 to 10%. A longer time isn't better: at 15000 Harvest Moon 64 dropped from 30 to 22 pictures a second. Save states work and can be exchanged with the normal way of drawing. It made no measurable difference to the battery at normal game speed, but that could only be judged from how far the battery voltage dips: `battery/current_now` shows the charging current only, and the power chip's Linux driver has no reading for discharge. It was tested with the four games above only. In games whose drawing lists wait for the game (some by Boss Game Studios), it is meant to turn itself off; that part was only tried with a faked list.

When comparing speeds, add `--set Core[RandomizeInterrupt]=False`. Otherwise every run plays a little differently, and the same frame numbers show different scenes.

`userland/gopher64/` holds patches for Gopher64 and Mesa's Vulkan driver. It runs and draws correctly, but at roughly a sixth to a half of real speed in most of what was tested, so it is set aside. The launcher and `vulkan.sh` there were not finished.

## Bluetooth

`userland/bluetooth/` builds a self-contained `bluetooth/` folder with [BlueZ](https://www.bluez.org), [BlueALSA](https://github.com/arkq/bluez-alsa) and a private D-Bus, all from Ubuntu, and `rg-bt`, which runs them. In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out`: `build.sh deps`, `build`, `bundle`. It is not in an image unless you build it first.

- Pairing asks for no number: most headphones and controllers cannot show one. The handheld only accepts the device that you chose, and only while you pair it.
- The keys of paired devices are in `/var/lib/bluetooth`, readable by root only.
- Headphones play what the games play, with the SBC codec, and have a volume of their own. The volume buttons change it while they are connected. Their microphone is not used.
- SNES and PlayStation games for three or four players need a multitap, which is not set up yet.

## Credits

From [ROCKNIX](https://github.com/ROCKNIX/distribution) at commit [6e1b1bf4](https://github.com/ROCKNIX/distribution/tree/6e1b1bf4d3a413e18fae91e67d3636fca4590d3c):

| Here | What it is |
|---|---|
| `kernel/patches/` 0001 to 0035 | ROCKNIX's patches, carried to Linux 7.4. Only 0127 and 0161 needed rebasing |
| `kernel/patches/` 0036 | Two ROCKNIX device trees, plus our Makefile entries, video decoder and USB changes |
| `kernel/patches/` from 0037 | Ours, not from ROCKNIX |
| `kernel/configs/linux-rocknix-h700.config` | Unmodified; our changes are in `linux.fragment` |
| `kernel/firmware/panels/` | Unmodified panel data. We have not found a stated licence for these two files |
| `bootloader/uboot/`, `bootloader/atf/patches/` | Unmodified, except for what is ours: U-Boot patches from 0003 and `anbernic_rg35xx_h700_defconfig`, which adds finding out the memory and the LCD |
| [`rocknix-joypad`](https://github.com/ROCKNIX/rocknix-joypad) | Gamepad driver, downloaded during the build |

The kernel patches are the work of Philippe Simons, Jernej Skrabec, Ryan Walklin, Chris Morgan, Richard Genoud, James Hilliard, Hironori KIKUCHI, Jacob Cook, Kailash (kailashrs), Ilya Titov, Arun Iyengar, tiopex, brooksytech, spycat88 and the ROCKNIX team. Some were written for the mainline kernel and collected by ROCKNIX. Each patch file names its author, links to the original and says what changed here. Keep those headers when regenerating patches.

The suspend code that TF-A loads is [`h700-suspend-stub`](https://github.com/MagnominusGit/h700-suspend-stub) (GPL-2.0-or-later), also downloaded during the build.

## Not included yet

- Business (802.1X) Wi-Fi networks.
- The game menus, emulators and Bluetooth: they are built apart, see [Game menus](#game-menus) and [Bluetooth](#bluetooth).

Licences: GPL for the kernel, U-Boot and BusyBox parts (the GPL-2.0 text is in `LICENSES/GPL-2.0.txt`); BSD for wpa_supplicant; LGPL-2.1 for libnl; Apache-2.0 for OpenSSL; GPL and LGPL for BlueZ, MIT for BlueALSA, GPL or AFL for D-Bus and LGPL for GLib (their texts are in `/opt/bluetooth/licences`); BSD-3-Clause for TF-A; Realtek firmware under its linux-firmware licence.

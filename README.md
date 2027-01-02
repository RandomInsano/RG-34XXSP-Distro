# rg34xxsp-linux

A small Linux distribution for the Anbernic RG34XX SP that starts straight into its own game menus. Pick a console, pick a game, play.

- 18 consoles, from the Atari 2600 to the PlayStation and Nintendo 64, with save states and box art
- Sleeps when you close the lid, and goes back to where you were after switching off
- Games and saves are on a drive of their own, which opens on a computer over the USB cable
- Wi-Fi, and Bluetooth for headphones and up to four controllers
- Controllers on a USB-C cable too
- One image for every RG34XX SP, whichever memory and LCD it has

Inside: Linux 7.4, U-Boot 2026.01, TF-A 2.12 and a static BusyBox 1.38 userland. The original card is never touched: take ours out and the handheld is as it was.

**Built on [ROCKNIX](https://github.com/ROCKNIX/distribution).** Most of the kernel patches come from ROCKNIX, as do the gamepad driver, panel data, base kernel config, and the first U-Boot and TF-A patches. On top of those are kernel patches of our own, for LPDDR3 memory, the X and Y buttons and a hang on waking. Thank you to its team and contributors. This is a separate project, not affiliated with or endorsed by ROCKNIX; please report problems here, not to them. See [Credits](#credits).

**Contents:** [Install](#install) · [Add games](#add-games) · [Use](#use) · [Update](#update) · [Problems](#problems) · [Develop](#develop) · [Credits](#credits) · [Licences](#licences)

## Install

You need an RG34XX SP, a spare SD card (4 GB at the very least) and a computer with a card reader. **Everything on the card is erased**, unless it already holds this system.

1. Download `rg34xxsp.img.gz` and `rg34xxsp.img.gz.sha256` from the [releases](https://github.com/RandomInsano/RG-34XXSP-Distro/releases).
2. Check the download, in the folder it is in:

   ```sh
   shasum -a 256 -c rg34xxsp.img.gz.sha256    # macOS
   sha256sum -c rg34xxsp.img.gz.sha256        # Linux
   ```

3. Write it to the card with [balenaEtcher](https://etcher.balena.io) or [Raspberry Pi Imager](https://www.raspberrypi.com/software/) ("Use custom"). Neither needs the file unpacked.
4. With the handheld switched off, put the card in the first slot and press power.

The first start takes longer, restarts once and says so on the screen: it makes room for a games drive in the rest of the card. The screen can stay black for some seconds before that, while the handheld finds out which memory it has.

Then it asks how to store your games, and a bar shows how far setting up the drive is. Leave the handheld switched on until that is done. If it goes off all the same, it asks again at the next start.

| | ext4, suggested | FAT32 |
|---|---|---|
| If the power goes out | Saves are less likely to be damaged | More likely |
| On a computer, over the cable | Mac, Windows or Linux, over a network link | Any computer, as a USB drive |
| While a computer uses it | You can go on playing | You can't play |
| In a card reader | Linux, others need extra software | Any computer |
| Largest file | 16 TB | 4 GB |

**Changing it later erases your games and saves.** Copy them to a computer first. Then, in [a shell on the handheld](#a-shell-on-the-handheld), run `touch /etc/rg-games-new && reboot`: it asks again, and erases the drive once you choose.

## Add games

Plug USB-C into a computer and open the games drive there. With **ext4**, the handheld always has the same address on the cable:

- **Mac:** in the Finder, open Network, then "RG 34XXSP", and connect as Guest. If it isn't listed, choose Go, then Connect to Server (Cmd-K), and enter `smb://10.34.34.1/Games`.
- **Windows:** in File Explorer, type `\\10.34.34.1\Games` in the address bar. If it asks for a name and password, both are `games`. *Not tried on a Windows PC yet.*
- **Linux:** open `smb://10.34.34.1/Games` in the file manager, with the name `games` and the password `games`. *Only tried with `smbclient`.*

**Wait until copying is done before you unplug:** a Mac may not say that a file was cut short.

With **FAT32**, a USB drive named `RG34GAMES` appears. **Eject it before unplugging.**

Either way, copy games into the folder for their console in `roms/`, named as below, and BIOS files into `bios/`. Your saves are in `saves/`.

| Folder in `roms/` | Console | Emulators, the first is the default |
|---|---|---|
| `nes` | NES | FCEUmm |
| `snes` | Super Nintendo | Snes9x 2010, Snes9x |
| `n64` | Nintendo 64 | Mupen64Plus with GLideN64 |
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

- **Archives:** games can be zip, 7z or rar archives, or not packed. An archive may hold many versions of a game: names from GoodTools, No-Intro and Redump are read, one version is suggested and the others can be chosen.
- **Speedruns** of Super Nintendo games can be watched: put the speedrun next to the game's file with the same name, such as `Super Mario World.zip` and `Super Mario World.smv`. Once the game is unpacked, its page has "Watch speedrun". Menu pauses or quits; nothing is saved, and your own saves are not touched. It has to be an SMV file of Snes9x for one player, recorded from switching the console on, with the same version of the game. **Most downloaded speedruns go wrong after a while**: they were recorded in other emulators, whose timing differs a little from Snes9x 2010.
- There is no arcade or Nintendo DS yet.

## Use

- **Menu** during a game: save state, load state, quit. Hold it for three seconds to close a game that froze.
- **Power** opens a menu to hibernate or shut down. Both switch off; after hibernating, the next start goes back to where you were, and a game waits in its pause menu. Closing the lid sleeps, and so does leaving the handheld alone. When it is off, a short press turns it on; with the lid closed, the red LED blinks three times and it stays off.
- **The volume keys** change the volume, which is remembered.
- **Y** opens the settings: Wi-Fi, Bluetooth, date and time, brightness, box art, sharing games over USB, space for unpacked games.
- **Saves** are in `saves/CONSOLE/GAME/` on the games drive. The games' own saves are written every 10 seconds and when you quit. Save states only load in the emulator and version that made them. A Nintendo 64 game's saves from before it had a `.srm` file, in its folder or in `saves/n64/`, are used when you next start it; the old files stay there, and once you've checked the game you can delete them. Keep a copy of your saves on a computer.
- **Share games over USB** in the settings is on at first. Off, the cable only charges, and [SSH](#a-shell-on-the-handheld) still works. Turned on again, a connected computer gets the games at once.
- **A games drive with ext4** is used by the handheld and a computer at the same time.
  - Anyone who holds the cable can use it, as with a USB drive. It cannot be reached over Wi-Fi.
  - New games appear in the menus a few seconds after the copying ends.
  - What the handheld adds can take half a minute to show in an open folder on a Mac.
  - While a computer is connected to it, closing the lid does not sleep.
- **A games drive with FAT32** is used by one side at a time.
  - The computer has it from plugging in until you eject it or unplug. To hand it over again, unplug and plug in.
  - While a game runs, the handheld keeps it; it appears on the computer when the game ends.
  - While the computer has it, closing the lid does not sleep.
- **Unpacked games** go in `cache/`, which may use 1/8 of the card; the settings can change that. When it is full, the least useful ones are removed, and favourites outlast games played once. For PlayStation and Sega CD, discs are unpacked one at a time.
- **Box art** comes from [libretro-thumbnails](https://github.com/libretro-thumbnails) on GitHub when Wi-Fi is on. That tells GitHub which games you have, and the connection's certificate is not checked (BusyBox cannot). To turn it off: Y, "Download box art over Wi-Fi".
- **A controller on the cable:** plug it into the USB-C port. It gets power from the handheld after about a second, and the first free player. Tried with an 8BitDo SN30 Pro and a USB-C to C cable, also across sleep. While the port has a controller, a computer cannot see the handheld. When changing from a computer or charger to a controller, unplug the cable at the handheld too: with a cable left in, the port stays ready for the computer.
- **Bluetooth:** what is paired connects again when it is turned on. Tried on the handheld with a JBL Flip 6 speaker and an 8BitDo SN30 Pro controller; the rest was only tested between two emulated handhelds.
- **Wi-Fi** takes WPA2 and WPA3 passwords, not business (802.1X) networks. Passwords are kept in plain text in `/etc/wifi`, readable by root only. To save the battery, the radio only runs while something needs it: missing box art, the clock once a day, or the open settings. So the signal in the corner is mostly gone, also while you play.
- **Clock:** set once a day over Wi-Fi from `pool.ntp.org`, or by hand in the settings.

### A shell on the handheld

**Nobody can log in to a handheld as it comes**: it has no password and no key. To log in to yours, give it your SSH key:

1. Plug USB-C into a computer, with "Share games over USB" on in the settings, as it is at first. Open the games drive there, as in [Add games](#add-games). Copy your public key, such as `~/.ssh/id_ed25519.pub`, onto it as a file named `authorized_keys`, next to `roms/` and with nothing after the name. It can hold several keys, one on each line.
2. Eject the drive and unplug the cable. The handheld moves the file to its boot partition, in place of the one before.
3. Restart the handheld. Later changes to the keys count at once.

To see who can log in, or to delete the file so that nobody can, put the card in a computer and open its first partition, `RG34BOOT`. Whoever has the handheld in hand can add a key too, over the cable or on the card. It takes the place of yours, so if your key stops working, look at what is in that file.

Then plug USB-C into a computer and run `ssh root@10.34.34.1`. It is a USB network link (CDC-NCM); the computer gets its address from the handheld. SSH takes keys only and listens only on the USB link. Copy files with `scp -O` (there is no SFTP server). A newly written card has a new host key, so clear the old one with `ssh-keygen -R 10.34.34.1`.

Commands there:

| Command | What it does |
|---|---|
| `rg-wifi scan`, `rg-wifi join "NAME"`, `rg-wifi forget ["NAME"]` | Wi-Fi without the menus |
| `rg-wifi start`, `rg-wifi stop` | Keep Wi-Fi on until a restart, or let it go |
| `rg-bluetooth look`, `state`, `pair ADDRESS` | Bluetooth without the menus |
| `rg-clock hand`, `rg-clock auto` | Who sets the clock |
| `rg-cache share 4` | Give unpacked games 1/4 of the card (2, 4, 8 or 16) |
| `rgctl input`, `rumble 500`, `tone`, `mixer` | Test the buttons, motor and speakers, and list the audio controls |

## Update

Write the new image to the same card, as in [Install](#install). Games, saves and the menus' settings are on the games drive, which stays. Everything else starts afresh: your SSH key, Wi-Fi networks, paired devices and anything in `/root`. Copy `saves/` to a computer first all the same.

## Problems

- **Black screen on a new handheld:** the very first start may try the wrong kind of memory, restart, and then remember. If it switches off instead, unplug USB and press power again.
- **The picture is blank or garbled:** there are two LCDs, and the boot loader asks which one it is. To choose yourself, put the card in a computer, open `extlinux/extlinux.conf` on the first partition (`RG34BOOT`) and change `default panel-auto` to `default panel-v1` or `default panel-v2`, with no spaces after it.
- **It does not start or it hangs:** `debug/` has two recorders to send along with a report:
  - `debug/startup-log/` saves the kernel log and display state to `rg-log.txt` on the first partition. After [building an image](#build-an-image), pack it with the BusyBox from there:

    ```sh
    d=$(mktemp -d); mkdir "$d/bin"
    cp debug/startup-log/* "$d/"; chmod 755 "$d/init"
    cp build/out/busybox-root/bin/busybox "$d/bin/"
    (cd "$d" && find . | cpio -o -H newc | gzip) > rg-log.cpio.gz
    ```

    Copy `rg-log.cpio.gz` to the first partition and add the line `initrd /rg-log.cpio.gz` to each entry in `extlinux/extlinux.conf`.
  - `debug/hang-log/install.sh` puts a recorder on the handheld over the cable, which keeps what led up to a hang in `/root/hang`. It needs [your SSH key on the card](#a-shell-on-the-handheld).
- **Known limits:** The menus and games do not take USB keyboards. The video decoder is kept off the IOMMU, because on 7.4 that blacks out the display. The Wi-Fi chip's own power saving is off: one handheld stopped passing data on 2.4 GHz, perhaps because of it, and another did not. The radio is off anyway while nothing needs it. SNES and PlayStation games for three or four players need a multitap, which is not set up yet.

Please report problems in the [issues](https://github.com/RandomInsano/RG-34XXSP-Distro/issues), with what the settings say under system information.

## Develop

### Layout

| Folder | What it holds |
|---|---|
| `kernel/` | Linux config, patches and the panel data built into it |
| `bootloader/` | U-Boot and TF-A configs and patches, and the boot menu (`extlinux/`) |
| `rootfs/overlay/` | Files copied as they are onto the root filesystem, including our `rg-*` scripts |
| `userland/frontend/` | The game menus, in Rust, and the build of the libretro emulators |
| `userland/frontend/design/` | The design of the menus, and the photos behind the pictures of the consoles |
| `userland/frontend/approved-screens/` | [Pictures of the menus](userland/frontend/approved-screens/README.md), which the tests compare with |
| `userland/mupen64plus/` | The graphics driver, and a Nintendo 64 emulator without the menus |
| `userland/bluetooth/` | BlueZ, BlueALSA and the service that runs them |
| `userland/samba/` | Samba, which shares a games drive with ext4, and the program that shows it in the Finder |
| `userland/` (the rest) | Build settings for BusyBox, wpa_supplicant and Dropbear |
| `tools/` | Our own compiled programs, one folder each, and scripts for a computer |
| `tests/` | The image in QEMU, the game checker and the box art cache |
| `debug/` | Recorders for starts and hangs, see [Problems](#problems) |
| `build/`, `local/`, `image/` | What `build.sh` makes, your SSH key and film for the start, and images you keep; git ignores all three |

`build.sh` builds the system; `sources.txt` pins each of its downloads by checksum.

### Build an image

The system, on Debian or Ubuntu (arm64 or x86-64, a virtual machine will do), in a folder whose path has no spaces, on a case-sensitive filesystem:

```sh
./build.sh deps    # once, uses sudo
./build.sh         # -> build/out/rg34xxsp.img
```

Everything is built in `build/`, which git ignores and you can delete at any time. To build elsewhere, set `WORK` to that folder.

With your public key in `local/authorized_keys`, `build.sh` puts it on the boot partition, so you can [log in](#a-shell-on-the-handheld) from the first start. **Keep such an image to yourself:** your key opens every handheld that runs it, until its owner deletes the file.

A film in `local/splash/splash.ivf` plays at each start while the menus read the games drive, and any button skips it: VP8 without sound, 720 by 480, 30 pictures a second, at most 4 MB. `tools/update-handheld.sh` installs it too. Releases have none.

To have it start as soon as the LCD is on, about 0.4 seconds sooner, build the small program that plays it before the system is there, with the step `start` of the [menus](userland/frontend/BUILD.md)' `build.sh`. `./build.sh image` then puts both on the boot partition. On a handheld that runs already, also after changing the film:

```sh
tools/early-film.sh pack build/out/rg-start local/splash/splash.ivf film.cpio.gz
tools/early-film.sh install film.cpio.gz    # tools/early-film.sh remove goes back
```

If it does not start any more after that, put the card in a computer and rename `extlinux/before-film.conf` on `RG34BOOT` to `extlinux.conf`.

That image has no menus, emulators, Bluetooth or Samba: it shows a status page, and a new games drive gets FAT32 without asking. Those are built apart, each in an Ubuntu 26.04 **arm64** container that sees its folder as `/s` and the output folder as `/out`. With Docker, starting from the top of the repository:

```sh
part() { docker run --rm --platform linux/arm64 -v "$PWD/userland/$1:/s" -v "$PWD/build/out:/out" ubuntu:26.04 bash -ec "$2"; }

part frontend    'for step in deps sources cores front bundle; do /s/build.sh $step; done'
part mupen64plus 'for step in deps sources build; do /s/build.sh $step; done
                  for step in deps source_ tools driver; do /s/mesa.sh $step; done; /s/build.sh bundle'
part bluetooth   'for step in deps build bundle; do /s/build.sh $step; done'
part samba       'for step in deps sources build bundle; do /s/build.sh $step; done'

./build.sh image   # again, now with all of them in it
```

More about each: [menus](userland/frontend/BUILD.md), [Nintendo 64](userland/mupen64plus/README.md), [Bluetooth](userland/bluetooth/README.md).

### Try a change on the handheld

Over the USB cable, with an image on the card that has the menus, and [your SSH key](#a-shell-on-the-handheld). This builds the menus on a Mac or Linux and installs them with everything in `rootfs/overlay/`, without writing the card again:

```sh
tools/update-handheld.sh           # install
tools/update-handheld.sh --undo    # back to before the last update
```

The Bluetooth service goes along when `BLUETOOTH` names the folder that its build made: do that when `userland/bluetooth/*.c` changed, as the menus and the service have to match. The emulators go along when `EMULATORS` names the folder that `userland/frontend/build.sh` made. The kernel, BusyBox and the graphics driver take a full build and a new image. On the handheld itself, `rg-update undo` goes back too.

To ask GitHub only once for each picture of box art, run `tools/art-cache.py FOLDER --listen 0.0.0.0` on a computer and add the line `setting`, `cover-cache`, `http://ADDRESS:8034` to `saves/frontend.txt`, with tabs between the three, while the menus are not running. `tools/dummy-games.py` makes a large library of games with nothing in them.

### Test

```sh
tests/test-qemu.py                        # the image in a virtual machine; needs qemu-system-aarch64
tests/test-rg-good.py
tests/test-art-cache.py
userland/frontend/ci/check-all.sh         # what a commit to the menus must pass
userland/frontend/test.py /tmp/rg-test    # the menus on this computer, compared with approved screenshots
userland/frontend/test-n64.py FRONTEND LIBRARIES    # a Nintendo 64 game in the real emulator; needs arm64 Linux
```

How fast the emulators are is measured on the handheld, with free games to download: see [BUILD.md](userland/frontend/BUILD.md#free-games-to-measure-with).

QEMU starts the kernel and userland, presses the power button, makes the games drive with either filesystem, hands it over a simulated cable and shares it over the network. It cannot test the handheld's own hardware. On every push, GitHub Actions builds the whole image, with the menus, emulators, Bluetooth and Samba, runs the first three tests and keeps the image as a build artifact. The other two run when the menus changed.

### Change a patch

Every patch is a plain diff with a note at the top that says who wrote it, where it comes from and why it is there. Keep those notes when regenerating one.

| Patches | Applied by, in order of name |
|---|---|
| `kernel/patches/`, `bootloader/uboot/patches/`, `bootloader/atf/patches/` | `./build.sh unpack` |
| `userland/mupen64plus/patches/core/`, `gliden64/` | `userland/mupen64plus/build.sh sources` |
| `userland/frontend/patches/EMULATOR/` | `userland/frontend/build.sh sources` |

Sources that were unpacked before stay as they are: remove their folder in `build/src` (or the container's `/work`) after changing a patch.

### Make a release

Releases are built on GitHub, never on someone's own computer, so no key can end up in them. The build stops if one does.

1. Push a tag that starts with `v`:

   ```sh
   git tag v1.0
   git push origin v1.0
   ```

2. `.github/workflows/build.yml` builds everything afresh, tests it and makes a **draft** release with the image and its checksum.
3. Start that one image on every kind of RG34XX SP there is: the first ones, with LPDDR4 memory, and those made since 2026, with LPDDR3. They also come with two different LCDs. The image finds out by itself which it runs on, and that can only be tested on the handhelds.
   **Not done yet:** the boot loader exactly as `build.sh` makes it was never started on a handheld. So far they ran an earlier build of it, with the memory voltage corrected by hand.
4. Publish the draft.

## Where the hardware support comes from

- **Knulli** (`knulli-linux` 57afa662): the hardware reference. Its H700 drivers are prebuilt modules for Linux 4.9.170 and cannot load on another kernel, so none are copied. Its stock bootloader and device tree showed how the memory of the first units is set up (LPDDR4 at 672 MHz), and its scripts supplied the lid, rumble and backlight behaviour that `rgctl`, `rg-suspend` and `rg-brightness` reimplement on standard interfaces.
- **ROCKNIX** (`distribution` 6e1b1bf4): the working drivers for current kernels. Display, PWM backlight, panel data, gamepad, suspend and clock patches, written for 7.3.5 and carried to 7.4 here. Two needed rebasing: 0127 (SDIO Wi-Fi) and 0161 (display suspend).
- **Mainline**: Mali G31 (panfrost), RTL8821CS Wi-Fi (rtw88) and Bluetooth, AXP717 power, audio codec, SD, USB.

## Credits

From [ROCKNIX](https://github.com/ROCKNIX/distribution) at commit [6e1b1bf4](https://github.com/ROCKNIX/distribution/tree/6e1b1bf4d3a413e18fae91e67d3636fca4590d3c):

| Here | What it is |
|---|---|
| `kernel/patches/` 0001 to 0035 | ROCKNIX's patches, carried to Linux 7.4. Only 0127 and 0161 needed rebasing |
| `kernel/patches/` 0036 | Two ROCKNIX device trees, plus our Makefile entries, video decoder and USB changes |
| `kernel/patches/` from 0037 | Ours: the voltage LPDDR3 needs, X and Y on their own pins, the Wi-Fi driver's hang on waking, and controllers on the USB-C port |
| `kernel/configs/linux-rocknix-h700.config` | Unmodified; our changes are in `linux.fragment` |
| `kernel/firmware/panels/` | Unmodified panel data. We have not found a stated licence for these two files |
| `bootloader/uboot/`, `bootloader/atf/patches/` | Unmodified, except for U-Boot patch 0002, which we reworked, and what is ours: U-Boot patches from 0003 and `anbernic_rg35xx_h700_defconfig`, which adds finding out the memory and the LCD, a faster start, and staying off with the lid closed |
| [`rocknix-joypad`](https://github.com/ROCKNIX/rocknix-joypad) | Gamepad driver, downloaded during the build |

The kernel patches are the work of Philippe Simons, Jernej Skrabec, Ryan Walklin, Chris Morgan, Richard Genoud, James Hilliard, Hironori KIKUCHI, Jacob Cook, Kailash (kailashrs), Ilya Titov, Arun Iyengar, tiopex, brooksytech, spycat88 and the ROCKNIX team. Some were written for the mainline kernel and collected by ROCKNIX. Each patch file names its author, links to the original and says what changed here. Keep those headers when regenerating patches.

The suspend code that TF-A loads is [`h700-suspend-stub`](https://github.com/MagnominusGit/h700-suspend-stub) (GPL-2.0-or-later), also downloaded during the build.

## Licences

GPL for the kernel, U-Boot and BusyBox parts (the GPL-2.0 text is in `LICENSES/GPL-2.0.txt`); BSD for wpa_supplicant; LGPL-2.1 for libnl; Apache-2.0 for OpenSSL; GPL and LGPL for BlueZ, MIT for BlueALSA, GPL or AFL for D-Bus and LGPL for GLib (their texts are in `/opt/bluetooth/licences`); GPL-3.0 for Samba and LGPL-2.1 for GnuTLS (their texts are in `/opt/samba/licences`); GPL-2.0 and LGPL-2.0 for `mke2fs` and `chattr` from e2fsprogs; BSD-3-Clause for TF-A; Realtek firmware under its linux-firmware licence.

The menus are MIT or Apache-2.0, as you prefer. **Snes9x, Snes9x 2010, Genesis Plus GX and PicoDrive may not be sold or used commercially, so neither may an image that contains them.** The other emulators are free software, mostly GPL-2.0. Their repositories and exact versions are listed in `userland/frontend/build.sh` and `userland/mupen64plus/build.sh`.

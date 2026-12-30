# Plan for the menus

A draft. Delete this file when the last step is done; what stays true belongs in `ARCHITECTURE.md`.

What the menus have to do is described by `test.py`, the main `README.md` and the earlier C version (up to commit
e413575).

**Files on the games drive keep their format:** saves, save states, `frontend.txt` and unpacked games. Someone who
used the C version loses nothing.

## Libraries

Checked on 2026-12-25, in this order: advisories, licences and origins from the source alone; every build script read
in full; then clippy and a check build for the handheld in a sandbox without network.

Then a trial program that uses all of them was built on the Mac and run in a virtual machine, with the project's
kernel and the C libraries of an earlier image. All worked except `drm`, which only got as far as linking because the
virtual machine has no screen. Pictures, text and archives came out right, all 15 emulators loaded, and ALSA played into
its null device. Together the libraries add about 2 MB to the program. `drm`, `alsa` and `libloading` have since run on
the handheld, see step 2.

| Job | Choice | Licence | Result |
|---|---|---|---|
| Screen | `drm` 0.15 | MIT | works, on the handheld too |
| Buttons | `evdev` 0.13 | Apache-2.0 or MIT | works |
| Sound | `alsa` 0.12 | Apache-2.0 or MIT | works, but its build script asks `pkg-config` for ALSA, so checking on a Mac needs a stand-in for that (a few lines of shell) |
| Loading emulators | `libloading` 0.9 | ISC | works. We write the few libretro declarations we need, from `libretro.h` |
| Fonts | `swash` 0.2 | Apache-2.0 or MIT | works. `ab_glyph` and `fontdue` are out: `ab_glyph` uses `ttf-parser`, which is unmaintained (RUSTSEC-2026-0192); `fontdue` was not checked |
| PNG and JPEG | `image` 0.25, those two formats only | MIT or Apache-2.0 | works. Resizes too, so no library for that |
| Save states | `flate2` 1.1 | MIT or Apache-2.0 | works. Same gzip format as before |
| Zip | `zip` 9.10, deflate only | MIT | works |
| 7z | `sevenz-rust2` 0.30 | Apache-2.0 | works. Needs Rust 1.93 |
| RAR | `rar-reader` 0.1 | BSD-2-Clause | works. No dependencies, no `unsafe`, no build script. Its test archives: all 61 files that `bsdtar` also unpacked are identical. Archives in several parts differ, and we have not found out which of the two is wrong |
| Other system calls | `rustix` 1.1 | includes MIT | works |
| Downloads | the distribution's `wget` | | Works with no new library, but checks no certificates, as in the C version. `ureq` 3.6 as it comes is out: it brings `aws-lc-sys`, a large C library with a 2,300-line build script, and a licence that is not on our list |

`rars` was dropped unbuilt: 49 crates, one of them unmaintained, where `rar-reader` has none.

No library had a finding that clippy treats as an error. Many `unsafe` blocks have no comment to explain them: 640 in
`alsa`, 80 in `rustix`, 63 in `evdev`, 53 in `zip`, 37 in `drm`. So `alsa` stays behind a small module of our own.

Shapes, text layout, enlarging the game's picture and resampling its sound are our own code, as they were in C.

## Steps

Each step is one or more commits that pass `ci/check-all.sh`.

1. **Try the libraries.** Done on the Mac, see above. The menus are built there directly, with `ci/build-here.sh`; the
   container is only for the emulators. The GitHub job passed on 2026-12-25.
2. **Try the hardware.** Done. A small program on the handheld that shows a picture, reacts to buttons, plays a tone and
   loads one emulator. It is early because it is the part no test on the Mac covers, and it settles what `sys/` looks
   like.
   It is `examples/try-hardware`. On the handheld, on 2026-12-25:
   - Screen: a new picture every 16.66 ms, none missed in 300. Copying one to the screen takes 1.3 ms, at worst 1.6.
   - Sound: one second of tone took one second.
   - Emulator: FCEUmm ran a small cartridge of our own at full speed, 1.3 ms a picture, at worst 1.6.
   - Buttons: all 17 were pressed and let go. The sticks were not tried, only pressed in.

   *Done when* all four work on the handheld and the time to show a picture has been measured.
3. **Names, library and settings.** Done. Reading game names, `.library` and `frontend.txt`, and choosing the best version
   of a game. No hardware. Each parser gets a fuzz target.
   The "reads" and "languages" checks in `test.py` pass. Listing and unpacking archives came along, as a library needs
   the first. Fuzzing found two mistakes, both fixed; the inputs stay as seeds.
4. **Drawing.** Done. Shapes, text and pictures, with the benchmark. On the handheld, on 2026-12-25, in milliseconds
   (usual, slowest): enlarging a Game Boy picture 1.1, 1.5; PlayStation at its largest 2.5, 2.8; a screen full of box
   art 5.4, 5.7; a screen full of rows 1.4, 1.9, and 3.5 the first time. The fonts are part of the program now.
   On 2026-12-27, with the menus running beside it: box art with names 6.6, 12.0, and 13.7 the first time; the home screen
   with all consoles 6.6, 12.4 and 13.6. So a move of the highlight fits a refresh of the screen, but not the limit of 8.
   *Done when* the benchmark runs on both machines and the time limits are in `CLAUDE.md`.
5. **Menus.** Done, to the design "Emulator Front End" of 2026-12-27; `DESIGN.md` says what differs. Every screen that has to do with games, one module
   each, and the runner for test scripts. Wi-Fi, clock and brightness are step 9.
6. **Unpacking.** Done. Zip, 7z and RAR on threads of their own, making room with `rg-cache`, damaged archives, several
   discs. `test.py` runs on this computer now, without the container, and waits for events.
7. **Playing.** Built, but not tried with real games. The separate program for a game: picture, sound, pause menu, saves and save states. Nintendo 64 games
   run in the same program, through libretro too since 2026-12-30; that was only tried in a virtual machine, with a game of our own (`test-n64.py`).
   On the handheld, on 2026-12-25, FCEUmm ran a cartridge of our own for ten seconds without a gap in the sound, with 31 %
   of one processor and 23 MB of memory. Told to stop, it saved and ended within 0.13 s. The menus took no measurable
   time in three idle seconds, and 16 MB.
   *Done when* all of `test.py` passes, also on GitHub, and each emulator has run a game on the handheld.
8. **Box art.** Built. From a Mac, real pictures came for 6 of 8 well-known games; the handheld's own Wi-Fi was not tried.
   Downloads on another thread. Pictures are decoded in a separate program without root rights, as before.
   *Done when* covers appear, and a damaged or oversized picture does no harm.
9. **System screens.** From the same design. Wi-Fi networks and passwords are built, and `rg-wifi` keeps several networks;
   joining one from the menus was not tried on the handheld. Built since,
   but never tried on the handheld: date and time, time zone, brightness, system information, the volume and brightness
   shown over a game, and Bluetooth. Of that, a speaker (JBL Flip 6) and a controller (8BitDo SN30 Pro) worked on the
   handheld on 2026-12-26, both at once in a Nintendo 64 game (in the standalone Mupen64Plus).

The menus are usable from step 7. Steps 3 and 4 do not depend on step 2, so they can go on while the handheld is not
at hand.

## Questions for the owner

1. **RAR.** `rar-reader` is a port of the C code the earlier version used (`libarchive`), with the same gaps:
   encrypted archives, RAR 2 and older, and solid RAR 4 archives beyond their first file. *Recommended:* use it. It
   is a first release, so a fuzz target of ours covers it.
2. **Box art certificates.** The handheld's `wget` does not check who sent the pictures, as before. A forged picture
   can at worst look wrong, as a program without rights decodes it. Checking needs a library that compiles C code
   (`ring`), or a `wget` or `curl` with certificates in the distribution. *Recommended:* leave it.

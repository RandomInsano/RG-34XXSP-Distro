# Building and checking rg-front

## Tools

| Tool | Needed for |
|---|---|
| Rust stable with `clippy`, `rustfmt` and the `aarch64-unknown-linux-gnu` target | building, testing, and checking the code as the handheld sees it |
| `nightly-2026-09-02` | building and running the fuzz targets |
| `cargo-deny` | licences of dependencies |
| `cargo-fuzz` | `ci/fuzz-all.sh` only |
| `7zz` or `7z` | `test.py`, to make archives |
| `python3` | comparing screenshots, `test.py` |
| `bash`, `git` | the scripts; the versions macOS has are enough |
| `ld.lld` (Homebrew's `lld`), `clang` (Xcode's), `7zz` | `ci/build-here.sh` only: building for the handheld on a Mac |

With `rustup` installed:

```sh
rustup toolchain install stable --component clippy,rustfmt --target aarch64-unknown-linux-gnu
rustup toolchain install nightly-2026-09-02 --profile minimal
cargo install --locked cargo-deny cargo-fuzz
```

Turn on the commit check, once per clone, from the top of the repository:

```sh
git config core.hooksPath userland/frontend/ci/git-hooks
```

## Check

```sh
ci/check-all.sh      # everything a commit must pass
ci/fuzz-all.sh 60    # fuzz for 60 seconds in all, on every processor core but one
```

## Build for the handheld

### The menus alone, on a Mac

Rust builds them directly. It needs the C libraries the program will run with, which any image with the menus
contains. Its second partition starts at 144 MiB:

```sh
gunzip -c rg34xxsp.img.gz | dd bs=1m iseek=144 of=root.ext4
7zz x root.ext4 opt/frontend
ci/build-here.sh opt/frontend/lib    # -> target/aarch64-unknown-linux-gnu/release/rg-front
```

### Installing them on the handheld

With the handheld connected over USB, from the top of the repository. This builds the menus with the libraries that
are on the handheld, so it needs no image:

```sh
tools/update-handheld.sh           # also installs changes in rootfs/overlay/
tools/update-handheld.sh --undo    # back to before the last update
```

### Trying the hardware

`examples/try-hardware` shows a picture, plays a tone, runs an emulator and lights up each button as you press it. With
the handheld connected over USB:

```sh
ci/build-here.sh opt/frontend/lib --example try-hardware
ci/try-hardware.sh root@10.34.34.1
```

`examples/try-overlay` shows a see-through notice above a running Nintendo 64 game, on a layer of the display chip, and
counts for how many refreshes each of the game's pictures stayed. The game has to be on the handheld already:

```
ci/build-here.sh opt/frontend/lib --example try-overlay
ci/try-overlay.sh root@10.34.34.1 /games/roms/n64/GAME.z64
```

### Measuring the battery

`examples/replay-movie` replays a Super Nintendo game from a movie of Snes9x (SMV, one player, from the start) and
counts the pictures that do not reach the screen in time. It has the pace of `src/player/handheld.rs` (`screen`), or lets the sound
card set it (`sound`), or measures only the emulator (`fast`). Movies of TASVideos do not stay in step in our emulators, so look
whether the game really gets anywhere. Here from picture 2350, 1800 pictures:

```sh
ci/build-here.sh opt/frontend/lib --example replay-movie
ci/replay-movie.sh root@10.34.34.1 GAME.smc MOVIE.smv snes9x2010 2350 1800 screen
```

A number after `screen` is the speed of the processor in kHz: `480000` is the lowest. Without a movie, `-` presses some usual
buttons.

### Free games to measure with

The examples of [OpenSNES](https://github.com/k0b3n4irb/opensnes) load the Super Nintendo emulators in different ways. **Keep them out of this
repository and of images.** OpenSNES is under the MIT licence and calls the art of these three CC0, but its own review has not
confirmed the licence of SNESMOD, which plays the music of `rooftop_run`. This puts them in `target/`, which git ignores:

```sh
mkdir -p target/test-games
curl -L -o target/test-games/opensnes.zip \
  https://github.com/k0b3n4irb/opensnes/releases/download/v0.56.0/opensnes-examples_v0.56.0.zip
echo "55e80f99564387312703bfa400311bcfcb46bf533a4f00e7aae54c16d2ded5b0  target/test-games/opensnes.zip" | shasum -a 256 -c
unzip -j -o target/test-games/opensnes.zip '*/bin/rooftop_run.sfc' '*/bin/mode7_racing.sfc' '*/bin/mode5_hires.sfc' \
  -d target/test-games
```

Then, with the handheld on its cable, 480 pictures of each at the lowest speed:

```sh
for game in rooftop_run mode7_racing mode5_hires; do
  ci/replay-movie.sh root@10.34.34.1 target/test-games/$game.sfc - snes9x2010 1000 480 screen 480000
done
```

"work" is the time for a picture, which has 16.7 ms; "left out" and how often the sound began say whether that was enough.
On 2026-12-30, with Snes9x 2010 and `patches/snes9x2010/`, none left out a picture:

| Game | What it draws | Full speed | At 480 MHz | At 1416 MHz | At 480 MHz without the patch |
|---|---|---|---|---|---|
| `rooftop_run` | A platform game that scrolls, with music | 60 a second | 60.0, 10.2 ms | 60.0, 4.7 ms | 59.9, 10.2 ms |
| `mode7_racing` | A race on a track that turns (mode 7) | 60 a second | 60.0, 13.4 ms | 60.0, 5.5 ms | 54.8, 17.9 ms |
| `mode5_hires` | A still page of 512 by 448 pixels, interlaced | 30 a second | 30.0, 28.0 ms | 30.1 | 27.5, 36.3 ms |

The emulator makes one picture of `mode5_hires` out of two halves, so each has 33.3 ms, and at 1416 MHz its "work" is mostly
waiting for the sound card. Nothing here tests the SuperFX chip: the SuperFX example of OpenSNES stays blank in Snes9x 2010.

To try an emulator that is not on the handheld, give its file (`.so`) in place of `snes9x2010`.

`examples/measure-battery` compares what a still, a moving and a resting screen take. The handheld stays on its cable, with
its battery at 85 % or less:

```sh
ci/build-here.sh opt/frontend/lib --example measure-battery
ci/measure-battery.sh root@10.34.34.1
```

### Everything, with the emulators

In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out`: `build.sh deps`,
`sources`, `cores`, `front`, `bundle`. The result is `/out/frontend`. `sources` also applies `patches/NAME/*.patch` to the
emulator of that name.

## Test the built program

`test.py` builds the menus for this computer (macOS or Linux), makes up a games drive, presses buttons by script and
checks what that did. It needs `7zz` or `7z`. Look at new or changed screenshots before approving them:

```sh
./test.py /tmp/rg-test
ci/compare-screens.py /tmp/rg-test/shots approved-screens --approve 01-home
```

`test-n64.py` plays a Nintendo 64 game from the finished menus, in the real emulator, and checks its pictures, buttons, saves and
save states. The game is our own (`../../tests/n64-game.py`). It takes half a minute, on arm64 Linux with a `/dev/dri/card*` and the folders
that this `build.sh` and `../mupen64plus/build.sh` make:

```sh
./test-n64.py /out/frontend /out/n64/lib /tmp/rg-n64
```

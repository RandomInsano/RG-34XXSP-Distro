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

`examples/measure-battery` compares what a still, a moving and a resting screen take. The handheld stays on its cable, with
its battery at 85 % or less:

```sh
ci/build-here.sh opt/frontend/lib --example measure-battery
ci/measure-battery.sh root@10.34.34.1
```

### Everything, with the emulators

In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out`: `build.sh deps`,
`sources`, `cores`, `front`, `bundle`. The result is `/out/frontend`.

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

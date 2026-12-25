# Building and checking rg-front

## Tools

| Tool | Needed for |
|---|---|
| Rust stable with `clippy`, `rustfmt` and the `aarch64-unknown-linux-gnu` target | building, testing, and checking the code as the handheld sees it |
| `nightly-2026-09-02` | building and running the fuzz targets |
| `cargo-deny` | licences of dependencies |
| `cargo-fuzz` | `ci/fuzz-all.sh` only |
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
gunzip -c rg34xxsp-frontend.img.gz | dd bs=1m iseek=144 of=root.ext4
7zz x root.ext4 opt/frontend
ci/build-here.sh opt/frontend/lib    # -> target/aarch64-unknown-linux-gnu/release/rg-front
```

### Trying the hardware

`examples/try-hardware` shows a picture, plays a tone, runs an emulator and lights up each button as you press it. With
the handheld connected over USB:

```sh
ci/build-here.sh opt/frontend/lib --example try-hardware
ci/try-hardware.sh root@10.34.34.1
```

### Everything, with the emulators

In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out`: `build.sh deps`,
`sources`, `cores`, `front`, `bundle`. The result is `/out/frontend`.

## Test the built program

`test.py /out/frontend RG-CACHE` in the same container, where RG-CACHE is `rootfs/overlay/usr/sbin/rg-cache`. It
fails until the menus exist. Look at new or changed screenshots before approving them:

```sh
ci/compare-screens.py SHOTS approved-screens --approve 01-home
```

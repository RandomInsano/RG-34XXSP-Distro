# rg-front

The game menus for the RG34XX SP: pick a console, pick a game, play it in a libretro emulator. A standalone Rust
project inside the distribution's repository, licensed MIT OR Apache-2.0. The emulators keep their own licences.

**Never tried:** a button that skips the film at the start, a game that takes over from that film, the first start with a new card, noticing games that a computer adds, the games drive on Windows, Bluetooth across sleep or with devices that go out of reach, games with more than one player, the volume and brightness
shown over a game, the clock over Wi-Fi and what `rg-about` says on a handheld, real games in the libretro
emulators, the sticks, joining a Wi-Fi network from the menus, box art over the handheld's own Wi-Fi, and falling asleep
by itself on the battery. Remove an item when it is done, and never report a check as passed when it did not run.

## Checks

- `ci/check-all.sh` runs everything a commit must pass and prints one line on success: formatting, conventions,
  clippy, tests, docs, `cargo deny`, the screenshot comparison's own test, and a build of the fuzz targets. Clippy and
  the docs also run for the handheld's Linux target, so that mistakes in the hardware modules show up on a Mac. The tests of
  `src/sys/` only run on Linux, so on GitHub.
- A git pre-commit hook is the gate, for people and agents alike. It formats, re-stages the files that were fully
  staged, then runs `ci/check-all.sh`. It does nothing when a commit has no files from this folder. Never bypass it.
  It is off in a new clone: `BUILD.md` has the command that turns it on.
- GitHub (`.github/workflows/frontend.yml`) runs `ci/check-all.sh` on arm64 Linux and 120 seconds of fuzzing on each
  push that changes this folder, and `test.py`. The emulators and the
  image are built on every push by `build.yml`.
- Never weaken a check, lint, limit or approved screenshot to make something pass; fix the code.
- When a rule can be checked by a tool, add it to `clippy.toml`, the lints in `Cargo.toml` or `ci/check-conventions.sh`.
- Dependencies: few, and with permissive licences only (`deny.toml`). ALSA is LGPL and is
  only ever loaded as a shared library.
- Before compiling a new or updated dependency, check its source without running it: `cargo deny check` after
  `cargo vendor` into a scratch folder, then read every new `build.rs` and procedural macro, also those of its
  dependencies. Clippy, `cargo check` and tests all run build scripts, so they come after. Compile it the first time
  in a sandbox without network. Prefer the library with fewer build scripts, and ask the owner about any that
  downloads, writes outside `OUT_DIR` or compiles C.
- `BUILD.md` lists every tool the scripts need. Agents never install tools: if one is missing, stop and point to it.

## Code structure

`clippy.toml`, `Cargo.toml` and `ci/check-conventions.sh` hold the rules a tool can check. The rest:

- Names say what a thing is for. Comments say why. Delete commented-out code.
- Types carry the lifecycle: each screen is an enum variant that holds only its own state, and so is each stage of
  unpacking. Enums over constants, newtypes over bare numbers, `Option`/`Result` over special values, typed errors.
- One module per screen. Commands apart from queries: drawing never changes state.
- One crate, with `std`. Screen, buttons and sound each have a module in `src/sys/`; menu logic never calls them, so
  it runs without a device.
- Every emulator is a libretro core. Our patches for one are in `patches/NAME/`, and `build.sh` applies them. Those for the Nintendo 64
  have counterparts in `../mupen64plus/patches/`, the same emulator without the menus: a fix may be needed in both.
- `unsafe` belongs only in the small modules of `src/sys/` that wrap C libraries or the hardware. If it seems needed
  anywhere else, stop and ask.
- Smallest visibility that works, borrowed arguments, no duplication, but no abstraction before a second use.

## Testing

- Tests sit beside the code, in a `tests` module at the end of the file, with names that read as sentences. They are
  exempt from the panic lints through one `cfg_attr(test, ...)`.
- Menu logic is deterministic: a test sends button presses and a made-up time, then checks the resulting screen. No
  device, network or real clock.
- Every parser of outside input has a fuzz target: game file names, saved settings (`frontend.txt`), the library index
  (`.library`), save states, speedruns (`.smv`), lists of box art, what `rg-wifi`, `rg-bluetooth`, `rg-about` and the kernel's list of radios say, the progress of `rg-games setup`, and our handling of what the archive library returns. An input that crashed one becomes a permanent
  seed. Run `ci/fuzz-all.sh` after changing a parser. Never schedule fuzzing.
- `test.py` runs the built program on this computer, on a made-up games drive, by pressing buttons. Its games run in
  `examples/test-emulator.rs`, which stands in for every real emulator.
- Its screenshots are compared with approved ones in the repository. For an intended change, look at the new picture
  and approve it in the same commit (`ci/compare-screens.py`).
- Scripts wait for events with `settle`, such as the end of unpacking, not for fixed times.
- Neither kind of test covers the real screen, buttons, sound or speed, nor an emulator that draws with
  the graphics chip. `test-n64.py` plays a Nintendo 64 game of our own in the real emulator, on arm64 Linux with a `/dev/dri/card*`, such as
  a virtual machine: run it after changing `sys/emulator/`, `emulator_settings` or that emulator's patches. It says nothing about speed. After changing the modules for the hardware, run
  `ci/try-hardware.sh` or say plainly that it was not done.

## Performance and memory

- Only measurements on the handheld (Cortex-A53) count; a Mac shows where to look. A change made for speed records
  the numbers before and after. Measure before committing to a design that depends on speed.
- `examples/benchmark` draws screens and enlarges emulator frames, without input or output, on both machines.
  `examples/benchmark-library` presses buttons with the `.library` file of a real card. Cards hold 60,000 files and more, so
  never go through all games for a button press or a picture.
- A frame lasts 16.7 ms at 60 a second. On the handheld, a menu draws within 8 ms, also the first
  time. Enlarging a game's picture takes at most 3 ms and copying it to the screen 2 ms; the emulator needs the rest.
- Never block drawing or a running game: card access, network and other programs belong on another thread.
- Do nothing when idle: redraw only what changed, and sleep until a button press or an event.
  Only the highlight's glow goes on, until the screen rests.
- Nothing allocates per frame while a game runs. Elsewhere `Vec` and `String` are fine.
- Store each piece of state once, in the clearest form. Drawing and the emulator loop read stored values and never
  parse again.
- Judge battery use with `ci/measure-battery.sh`: `battery/current_now` only reads while charging, reads too much, and
  says nothing above about 85 % charge, when the charger slows down by itself. Processor time shows where to look.

## Bad input and failures

Files on the card may be damaged, the card may be full, and the drive may leave at any moment. Box art is downloaded
over a connection whose certificate is not checked: treat it as hostile.

- Limit sizes, counts and depth before allocating. Keep the limits in `limits.rs`; when a user meets one, the screen
  explains it. File sizes are `u64`.
- An error the user can act on becomes a plain message that says what to do.
- Writes are all or nothing: write under a temporary name, flush to the card, then rename.
- "Could not read" is not "empty". Never replace settings, history or saves that failed to load.
- Nothing is written outside its own folder, whatever names an archive contains.
- Each game runs as a separate program, so that a crash or a freeze there returns to the menus with the saves intact.
- `rg-clock` keeps the clock right over Wi-Fi, unless the user sets it by hand in the menus. The system has the time of
  Greenwich, and only the menus know the user's time zone (`zone`). The clock can still be wrong if it was never set or its
  battery ran out, so numbers decide the order of saves, not dates.
- Code that uses the drive handles it being away.

## Workflow

- One logical change per commit; the message says why. Docs change in the same commit as the code.
- `docs/ARCHITECTURE.md` holds the modules, the threads and why they were chosen, in a page or two.
- `docs/DESIGN.md` says where the menus differ from the owner's design, and why. Keep it right when either changes.
- `docs/PLAN.md` ends with the questions the owner has to settle. Remove one once its answer is recorded.
- Read `libretro.h` before writing anything about emulators. An earlier version in C is in the git history, up to
  commit e413575: look there for how the hardware behaves, not for how to structure code.
- Check claims against the source, and say what was not checked.
- Project knowledge belongs in this repository, not in an agent's memory.
- Add a "Gotchas" section here when something catches us out, not before.

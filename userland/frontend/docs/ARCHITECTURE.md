# Architecture

One crate: a library with everything in it, and a small program that starts it.

| Module | What it holds | State |
|---|---|---|
| `key` | The buttons | done |
| `limits` | Every limit on what is accepted | grows with the rest |
| `script` | The commands `test.py` gives in place of buttons | parses; nothing runs them yet |
| `menu/` | What each screen shows and does, one module per screen. Never uses `sys/` | planned |
| `draw/` | Shapes, text and pictures, into memory | pixels only |
| `sound/` | Resampling the emulators' sound | a test tone only |
| `sys/` | The screen, the buttons, the sound card and libretro. The only place for `unsafe`. Linux only | works; the sticks, and buttons and saves for emulators, are missing |

`ci/check-conventions.sh` enforces the folder names: where `unsafe` may be, which modules may calculate without
checks, and that `menu/` stays away from the device.

## Decided

- Each game runs as a separate program, so that an emulator's crash cannot take the menus with it.
- The screen has two buffers: one is visible while the next picture is copied into the other. A picture is made in
  ordinary memory first.
- An emulator calls back without saying which one it is, so what it makes goes through one global value. One program
  holds one emulator, and never unloads it.
- Card access, network and other programs run on threads other than the one that draws.

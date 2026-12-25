# Architecture

One crate: a library with everything in it, and a small program that starts it.

| Module | What it holds | State |
|---|---|---|
| `key` | The buttons | done |
| `limits` | Every limit on what is accepted | grows with the rest |
| `script` | The commands `test.py` gives in place of buttons | parses; nothing runs them yet |
| `menu/` | What each screen shows and does, one module per screen. Never uses `sys/` | planned |
| `draw/` | Shapes, text and pictures, into memory | planned |
| `sound/` | Resampling the emulators' sound | planned |
| `sys/` | The screen, the buttons, the sound card and libretro. The only place for `unsafe` | planned |

`ci/check-conventions.sh` enforces the folder names: where `unsafe` may be, which modules may calculate without
checks, and that `menu/` stays away from the device.

## Decided

- Each game runs as a separate program, so that an emulator's crash cannot take the menus with it.
- Card access, network and other programs run on threads other than the one that draws.

# Architecture

One crate: a library with everything in it, and a small program that starts it.

| Module | What it holds | State |
|---|---|---|
| `key` | The buttons | done |
| `limits` | Every limit on what is accepted | grows with the rest |
| `script` | The commands `test.py` gives in place of buttons | done |
| `app/` | Runs the menus: the main loop, errands on the drive, unpacking, reading pictures, starting a game | done |
| `setup` | Where everything is, and what tests change about it | done |
| `player/` | Plays a game, in a program of its own: the pause menu, notices, saves. `game` knows neither screen nor clock; `handheld` and `scripted` run it | done |
| `names/` | What a game file's name says: title, languages, kind of version | done |
| `consoles` | The consoles, their folders and emulators | done |
| `drive`, `files` | Where things are on the games drive, and writing them safely | done |
| `archive/` | Listing and unpacking zip, 7z and RAR | done |
| `library/` | From files on the drive to games and versions, which version is best, what is unpacked | done |
| `covers/` | Which picture of a collection belongs to a game, and making a tile of it in a program without rights | done |
| `settings/` | Choices and history in `frontend.txt` | done |
| `text` | Numbers, sizes, and the order of names in a list | done |
| `menu/` | What each screen shows and does, one module per screen. Button presses and events go in; a view, as plain data, and requests come out. Never uses `sys/` | done, but for Wi-Fi, clock and brightness |
| `saves` | Save states: their names, and which there are | done |
| `draw/` | Shapes, text, pictures and enlarging a game's picture, into memory. Holds the fonts. `draw/screens/` paints the menus' views | done |
| `sound/` | Resampling the emulators' sound, and a test tone | done |
| `sys/` | The screen, the buttons, the sound card and libretro. The only place for `unsafe`. Only libretro and being told to stop work on a Mac too | works; the sticks were never tried |

`ci/check-conventions.sh` enforces the folder names: where `unsafe` may be, which modules may calculate without
checks, and that `menu/` stays away from the device.

## Decided

- A screen is described as plain data (`menu/view.rs`) and painted elsewhere. So tests read a screen as text, a screen is
  only painted again when its description changed, and how far a list has moved is known only where sizes are.

- Each game runs as a separate program, so that an emulator's crash cannot take the menus with it.
- The screen has two buffers: one is visible while the next picture is copied into the other. A picture is made in
  ordinary memory first.
- An emulator calls back without saying which one it is, so what it makes goes through one global value. One program
  holds one emulator, and never unloads it.
- Card access, network and other programs run on threads other than the one that draws. The main loop sleeps on one
  channel, where all of these arrive: buttons, events, pictures.
  - One thread does everything on the drive that the menus ask for, in the order they asked: a game has to be removed
    before another is unpacked into its place.
  - Each game being unpacked has a thread, and so has looking for games. Both take long.
  - One thread looks for missing box art, except while a game runs. `wget` from the distribution fetches it, and does not
    check who answers. So each picture is decoded by a program of its own (`fit-cover`) that has no rights and little
    memory, and only the tile it returns is written.
  - One thread reads pictures, one waits for buttons, one looks every two seconds at the battery and the drive.
- While a game runs, one thread does everything for each picture: a step of the emulator, enlarging, the screen, the
  sound. Writing to a full sound card waits, and that sets the pace. If the screen is still busy with the last picture,
  this one is left out, because waiting for it would leave gaps in the sound. Saves are written by another thread.
- The menus wait while a game runs. They tell it everything through its arguments, and learn from the number it ends
  with why it did not start.
- A save state is written when the user asks, when they save and quit, and when the handheld switches off. The last two
  replace each other. A save that cannot be read stops the game from starting, as playing on would replace it.
- With a script in place of the buttons, time only passes on `wait`, and the menus only see what happened in the
  background on `settle`. So the same script always gives the same pictures.

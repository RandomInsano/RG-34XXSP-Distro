# Architecture

One crate: a library with everything in it, and a small program that starts it. `DESIGN.md` says where the menus differ
from their design.

| Module | What it holds | State |
|---|---|---|
| `key` | The buttons | done |
| `limits` | Every limit on what is accepted | grows with the rest |
| `script` | The commands `test.py` gives in place of buttons | done |
| `app/` | Runs the menus: the main loop, errands on the drive, unpacking, reading pictures, starting a game | done |
| `setup` | Where everything is, and what tests change about it | done |
| `movie` | Reads speedruns: the buttons of every picture | done |
| `player/` | Plays a game, in a program of its own: the pause menu with its list of saves (`pause`, `saved`), notices, saves; or shows a speedrun (`watch`), then without any saves. `game` knows neither screen nor clock; `handheld` and `scripted` run it | done |
| `names/` | What a game file's name says: title, languages, kind of version | done |
| `consoles` | The consoles, their folders and emulators | done |
| `drive`, `files` | Where things are on the games drive, and writing them safely | done |
| `archive/` | Listing and unpacking zip, 7z and RAR | done |
| `library/` | From files on the drive to games and versions, which version is best, what is unpacked | done |
| `copies` | Whether a game is a known copy, by its checksum | done |
| `power` | The power menu, for the menus and for games | done |
| `covers/` | Which picture of a collection belongs to a game, and making a tile of it in a program without rights | done |
| `settings/` | Choices and history in `frontend.txt` | done |
| `timer` | How long something went on, and what is due every so often: when nobody presses a button, and later the time played | done; play time is not kept yet |
| `idle` | When the screen rests and when the handheld sleeps, for the menus and a paused game | done; falling asleep by itself was never tried on the battery |
| `date`, `zone` | The time and the date as text, one part of them changed, and the user's time zone | done |
| `levels` | The volume and the brightness, in steps | done; never tried on the handheld |
| `about` | Reading what `rg-about` says of the handheld | done |
| `text` | Numbers, sizes, and the order of names in a list | done |
| `menu/` | What each screen shows and does, one module per screen. Button presses and events go in; a view, as plain data, and requests come out. Never uses `sys/` | done |
| `saves` | Save states: their names, which there are, deleting one, and which one to go on from | done |
| `emulator_settings` | What we set differently from what an emulator prefers | done; never measured on the handheld |
| `draw/` | Shapes, text, pictures and enlarging a game's picture, into memory. Holds the fonts and the pictures of the consoles (`draw/consoles/`, with their sources and the script that made them). `draw/screens/` paints the menus' views | done |
| `wifi` | Wi-Fi networks, and reading what `rg-wifi` says about them | done; joining one was never tried on the handheld |
| `bluetooth` | Bluetooth devices, and reading what `rg-bluetooth` says about them | done |
| `seats`, `pad` | Which player has which controller, and what a controller's buttons and sticks mean | done; tried with one real controller on Bluetooth and one on the cable, never with several |
| `sound/` | Resampling the emulators' sound, and a test tone | done |
| `sys/` | The screen, the buttons, the sound card and libretro (`sys/emulator/`, with `chip/` for emulators that draw with the graphics chip). The only place for `unsafe`. Only libretro and being told to stop work on a Mac too | works; the sticks were never tried |

`ci/check-conventions.sh` enforces the folder names: where `unsafe` may be, which modules may calculate without
checks, and that `menu/` stays away from the device.

## Decided

- A screen is described as plain data (`menu/view.rs`) and painted elsewhere. So tests read a screen as text, a screen is
  only painted again when its description changed, and how far a list has moved is known only where sizes are.

- Each game runs as a separate program, so that an emulator's crash cannot take the menus with it.
- The screen has two buffers: one is visible while the next picture is copied into the other. A picture is made in
  ordinary memory first.
- `sys/screen/overlay` puts a small see-through picture above the screen's, on a free layer of the display chip, which
  mixes them. The kernel takes one change of the screen at a time, so the layer and the game wait for each other's, at
  most for one refresh. Measured above Zelda: the game shows 20 pictures a second with and without it, even when the
  notice changes at every refresh. The bar for the volume and brightness uses it above Nintendo 64
  games (`player/handheld`).
- A film may play at the start (`app/splash`, `draw/film`), when there is a `splash.ivf` in the menus' folder. It has the
  screen and a thread to itself until it ends, and the main loop goes on without a screen meanwhile: reading a large
  library cannot make the film stutter. Its last picture stays until the first games are there, between 1.5 and 5 seconds.
  A button ends it. `/run/rg-splash-shown` keeps it from playing again when the menus are started anew.
  - A game that comes back after hibernating loads behind the film. Its program opens the screen's device without owning
    the screen, which is enough to set up the graphics chip. Then it ends the film itself, takes the screen without
    setting it up anew, and flips to its picture: nothing is black between them (`Player::end_film`,
    `Screen::take_over`).
  - Such a game starts in its pause menu, so that the user says when it goes on. Not one step runs before that. Behind
    the menu is the picture that was saved with its place, for which hibernating saves one as large as the screen shows
    it (`SaveSize`). It stays until the game has made one of its own (`Unseen`), or for 5 seconds.
  - Right after a save state is loaded, a Nintendo 64 game shows two pictures from before it was saved, which are
    not in the state: they were blue in Conker and black in Zelda. Our patch in GLideN64 holds back what was not drawn
    since (`isLeftover` in `VI.cpp`), for up to 60 refreshes, or 15 if the game draws nothing with the chip at all.
  - It is VP8, decoded by `vp8-decoder`: Rust without dependencies or a build script. Measured with one film of 4 seconds,
    at the same likeness to the original: 1.3 MB as JPEG pictures, which needs no decoder, and 0.17 MB as VP8. AV1 took
    0.07 MB, but its decoder has eight times as much source and needs a C compiler. On the handheld a
    picture takes 8.6 ms, the slowest 10.9, of the 33 there are (`examples/benchmark`).
  - It starts before the rest of the system: `rg-screen` runs the menus while `/etc/init.d/rcS services` still starts
    drivers and the games drive, and `/run/rg-starting` is there until that is done. The menus wait for it behind the
    film. So the film starts 1.2 seconds after the kernel, where it was 2.8; the LCD is on after 0.7. Reading the
    menus' program ahead made it 0.2 seconds later, as the card was busy. Without a film, `rg-screen` waits itself.
  - Sooner still, 0.8 seconds after the kernel, with `start` (the program `rg-start`): the boot loader loads it and the
    film next to the kernel (`tools/early-film.sh`), so nothing has to come from the card. It is the first process, plays
    the film in a second one, and meanwhile mounts the card's system and becomes its `init`: the rest of the start takes
    as long as without it. The film's process holds a lock while it has the screen, and the menus leave it files that say
    they are ready or a button was pressed (`app/early`). A film that the menus play themselves works the same way, on a
    thread. It keeps its last picture up until theirs is there.
- An emulator calls back without saying which one it is, so what it makes goes through one global value. One program
  holds one emulator, and never unloads it.
- Card access, network and other programs run on threads other than the one that draws. The main loop sleeps on one
  channel, where all of these arrive: buttons, events, pictures.
  - One thread does everything on the drive that the menus ask for, in the order they asked: a game has to be removed
    before another is unpacked into its place.
  - Unpacking has a thread, and so has looking for games. Both take long. Games are unpacked one after the other, in the
    order they were asked for, also while a game runs (`app/errands`). The menus know the same order: only the first of
    their jobs is under way (`menu/unpacking`).
  - Looking for games trusts names (`library/scan`). FAT finds a file by reading its folder from the start, so asking
    each of 62,763 known files for its size took over four minutes of processor time at every start. A file that was
    replaced under the same name is read again when it cannot be unpacked, and a damaged archive once it changes. The first
    look at a card still takes minutes; it shows and keeps what it has as it goes.
  - Cards hold a lot: one has 128,278 versions, 16,406 files of them for one console. So nothing goes through all games for a
    button press or a picture. The library knows which games are a console's, and has the titles ready for a search;
    `menu/listing` keeps the last list. On the handheld, with that card (`examples/benchmark-library`): describing the
    home screen went from 200 to 0.1 ms, the longest list from 34 to 0.1 (12 the first time), a letter of a search from
    257 to 34, and putting the library together, on three threads, from 6.4 to 2.4 seconds.
  - A game can have thousands of versions: Super Mario World has 7,017 with its hacks. So `menu/last_best` keeps the best one
    of the last game, and only the rows near the focus are described. On the handheld, that took a press on the page of
    its versions from 5,150 to 0.8 ms, and on the page of the game from 21 to under 0.1.
    Hacks go by their own names there, as thousands of them share the tag `(SMW1 Hack)`. L2 and R2 skip to the next first
    letter, or by 100 versions.
  - One thread reads the game whose page is open and looks its checksum up in `/usr/share/good-games` (`copies`). It does
    that at every visit, so that the game is in memory when it starts. Another page or a game that starts stops it.
  - One thread looks for missing box art, except while a game runs or is unpacked: at most the picture it is at still
    comes. That unpacking was slower on Wi-Fi was only seen, not measured. Games on the screen come first; the others follow
    one a second, and after a refusal it rests for a minute, then two, up to 16. `wget` from the distribution fetches it, and does not
    check who answers. So each picture is decoded by a program of its own (`fit-cover`) that has no rights and little
    memory, and only the tile it returns is written.
  - One thread runs `rg-wifi`, which gives no news by itself. So it is asked every second while a network is joined,
    every two seconds while the settings or a screen above them are open, and else never. Looking for networks takes
    seconds and has a thread for that time. Until a network answers, only `/run` knows its password, so one that does not
    work is never kept.
    It also counts who needs the network, and tells `rg-wifi need` and, 20 seconds after the last one, `rg-wifi done`, which
    turns the radio off. The settings need it, a network that is being joined, and box art: only while there is a picture
    to fetch, and when there is no network within 45 seconds, not again for ten minutes. `rg-clock` needs it once a day.
    On the handheld, on 2027-01-02, with the menus standing still, the cable had to give about 70 mA less with the radio off
    than connected, or 0.3 W (three rounds). The chip's own power saving gave about 25 mA, and removing the driver no more
    than off. Joining again took 7 seconds.
  - One thread reads pictures, one waits for buttons, one looks every two seconds at the battery and the drive.
    With ext4, a computer adds games while the menus run. The kernel tells about them (`sys/games`), and that thread asks
    for another look at the drive once nothing was added between two of its rounds.
  - The drive of a new card is set up on a thread too, which reads how far `rg-games setup` is. Until the drive is there,
    the menus only show `menu/first_drive`.
- While a game runs, one thread enlarges and shows each picture and plays its sound. Meanwhile the emulator makes the next
  one in a thread of its own (`sys/emulator/runner`). Both are done before anything else happens, so saves and menus never
  see half a step. Saves are written by another thread.
  - A game within 1 % of the screen's 60 pictures a second follows the screen: each picture waits for the one before it,
    and the sound is stretched by as little to keep half of the sound card's room filled. When less than 30 % is, the game
    is too slow, and a picture is left out if the screen is still busy: waiting for it would leave gaps in the sound.
  - For other games (WonderSwan, Virtual Boy, European ones) writing to a full sound card waits, and that sets the pace.
    Pictures are left out in the same way.
  - Snes9x 2010 draws on yet another core: `BETTER` in `sys/emulator/callbacks` holds settings like that.
  - Measured on 2026-12-30 with `examples/replay-movie`, while Super Mario World scrolls. When all games followed the sound
    card, 226 of 1,800 pictures were left out at 1416 MHz, as its clock and the screen's drift past each other. Following the
    screen, none were. At 480 MHz, the lowest speed, a third was left out while one thread did everything (20 ms a picture), and
    none of 1,200 since the emulator has its own (11.4 ms, at worst 19).
- Nintendo 64 games run in Mupen64Plus-Next, a libretro emulator like the others, so saves, save states, settings and players
  work the same way for all games. Until 2026-12 it was the standalone Mupen64Plus, for its speed patches: they are carried over now
  (`patches/n64_gliden64/`). On the handheld, 400 pictures as fast as possible took it 13.6 s in Conker's Bad Fur Day (13.0 before),
  7.0 in Zelda (7.0) and 1.7 in Perfect Dark (2.3), measured once each.
  - It draws with the graphics chip, into buffers that our screen shows without a copy (`sys/emulator/chip`). The last picture
    is copied only for the pause menu and saves. The screen gets to know a buffer for one picture at a time: Mesa frees one that
    it has not needed for 1,000 pictures, and the next can have the same number. Remembering them made every fourth picture an
    old one, after a minute or two of Conker's Bad Fur Day.
  - The chip draws for one thread only, so this emulator does not run in `sys/emulator/runner`, but on the thread that shows its
    pictures. It plays the game on threads of its own meanwhile, and its sound can come between two steps.
  - It is told to make one refresh of the N64 at a time, whether that has a new picture or not. The
    sound card sets the pace, not the screen: the chip is often still drawing when the screen gets a picture, which then
    appears a refresh late. Waiting for that let Zelda run out of sound 8 times a second, at any clock.
  - Its sound comes at the rate the game chose, and the menus' own resampler does the rest.
  - The cartridge's memory is in the game's folder in `saves/n64/` as one `.srm` file, like all other games'. If there is none yet, the
    emulator reads what the standalone Mupen64Plus left, there or in `saves/n64/`. If that cannot be read, the game does not start.
    It loads the standalone's save states too.
  - Mesa is in `/opt/n64/lib`, from the standalone's build. The `frontend` script adds it for these games only (`play-on-chip`).
  - Mesa's shader cache is off. With only some of a game's shaders in it, Mesa crashed when several threads built the rest.
- The menus say which game to play through its program's arguments, and learn from the number it ends with why it did not
  start. While it runs, they do nothing but keep it company (`app/company`).
  - They read the buttons and sticks and pass them on, over a pair of Unix sockets (`player/link`); the game's end is its
    standard input. So an emulator that freezes cannot take the buttons away. Measured on the handheld: a press reaches
    the game 0.3 ms after the kernel noticed it.
  - The game answers when Menu is pressed, and every five seconds when it is asked. `app/watch` closes it when Menu is
    held for three seconds without an answer, or after 20 seconds of silence. A game that answers shows its pause menu
    instead, so holding Menu never costs anyone their place.
  - When the menus are gone, the game saves and ends.
- A save state is written when the user asks, when they save and quit, and when the handheld switches off. The last two
  replace each other. A save that cannot be read stops the game from starting, as playing on would replace it.
  - The pause menu lists all saves of a game, and the thread that writes saves also reads their pictures and deletes them.
  - An emulator has one disc loaded. So for a save on another disc the game saves the user's place and ends, with a note
    of the chosen save (`saves::choose`). The menus then start it again on that disc, or show the save and what has to be
    unpacked first.
- Things that move (`draw/motion`) remember where they were, and a painter says when it has to paint again. When nothing
  moves, nothing is painted. The highlight's endless glow is the exception: 20 pictures a second, until the screen rests.
- Left alone, the screen rests (`idle`, `draw/resting`): the light goes down to a quarter, and what was on the screen goes dark
  behind the time, the battery and what is being unpacked. It is painted again when one of those changes. Two minutes at first; a setting changes that, and another when the handheld sleeps. A game that is played is
  never left alone, a paused one is. The shoulder buttons, the sticks and the power button do not end the rest, as they
  are easily pressed by accident; any other button does, and does nothing else.
  - After ten minutes, unless changed, the handheld goes to sleep, but not on a cable, nor while a game is unpacked. Its hardware
    decides what ends that: the power button, the lid or a cable. The gamepad's buttons are read by asking them, which nothing does then.
  - `/run/rg-backlight` holds the light from before, so that a crash or switching off does not keep the low one.
- The buttons for the volume, and for the brightness with Menu held, are the menus' alone while they run, like the power
  button. A thread of its own sets the level (`sys/levels`), as the volume takes another program. It tells whoever has the
  screen, which shows a bar for a moment (`draw/level`) and never stops for it. Over a Nintendo 64 game that is a layer.
  - So Menu acts when it is let go, not when it is pressed, and not at all if the volume was changed in between.
- The clock has the time of Greenwich, and `zone` holds every city of the time zone database, 418 of them, which keep time in
  67 ways. BusyBox has no time zones, so `ci/make-zones.py` makes a table of them from the database. When a country changes
  its rules, run it again on the new database: it says how, and how to compare the result with the database itself.
- The best version of a game is a release in any language that the user reads. Among those the region decides, and only
  then which language was chosen first: nothing on the screen shows that order, so it must not outweigh the region.
- The distribution's `rg-bt` does all that has to do with Bluetooth. The menus read its state from one small file, and learn from
  the kernel when that changed (`sys/links`), so that nothing asks it over and over. They ask for something through `rg-bluetooth`, on a thread.
  - The radio takes a second to start, so opening the settings starts it (`Wish::Prepare`), and it stops when the user leaves
    them, unless something is paired. A new device is listed as soon as its kind is known, as many tell their name only ten seconds later.
  - A game goes on when headphones come or go: an ALSA plugin gives them its sound, and the sound card sets the pace either way.
  - The kernel makes an input device of each controller (`sys/pads`), which the menus and a game open themselves. The first
    controller is for player 1, along with the handheld's own buttons, and each one after that for the next free player.
    Who has which is kept in `frontend.txt`, so a controller
    gets its player back. One on the USB cable has no address of its own, so it gets the first free player every time.
  - A game stops at the pause menu when a controller in use is gone, and says which. After sleep it waits a moment
    first, as controllers take a while to come back. Those on Bluetooth are seen in its status; of one on the cable the
    menus tell the game (`Signal::Unplugged`).
- The processor's clock follows the work there is, for the battery (`S20hardware`, the kernel's `conservative` governor).
  1416 MHz needs 1.10 V and up to 1008 MHz 0.90 V is enough. Measured on the handheld with the Nintendo 64, 300 pictures
  at the game's speed: the mean clock was 501 MHz in Harvest Moon 64, 544 in Perfect Dark, 601 in Zelda and 978 in Conker's Bad
  Fur Day. The first three fell at most 43 ms behind, with 70 ms of sound in reserve. Conker stalled once for about 80 ms, as it
  does at 1416 MHz. `schedutil` jumps to the highest clock more often, and looking every 50 ms let Zelda fall more than
  40 ms behind. In the real menus, from their title pictures on, Zelda (20 pictures a second), Harvest Moon (30) and Perfect Dark
  (41 to 48) took a mean of 484 to 556 MHz, with one gap in the sound in 44 seconds. Conker took about 1000, and has gaps where a
  scene begins, as at 1416 MHz. In play on 2026-12-31, the same walk took as many pictures a second as at 1416 MHz: 24 in
  Conker's first meadow (a mean of 1264 to 1288 MHz) and 22 to 23 in Perfect Dark's first mission (882 to 898). Super Nintendo games took 480 to 500, at full speed and without a gap. While the menus have the screen, the clock stays at 1008 MHz or more (`sys/speed`): at 480 MHz the home
  screen takes 17 to 28 ms to draw. The battery's current was not measured.
- How strong the Wi-Fi signal is comes from `/proc/net/wireless`, on the thread that looks at the battery.
- `timer` knows no clock and nothing about what it is for. It can stop and go on, so it can also count how long a game is
  played without its pauses.
- While the menus run, the power button is theirs alone: `sys/buttons` takes it from the rest of the system. Without them,
  the system switches off when it is pressed, as it always did. The first press after sleep only wakes the handheld
  (`sys/awake`).
- Hibernating is switching off with a note of where the user was: the open screens, the game and what was being unpacked
  (`menu/resume`, in `frontend.txt`). It is used once, at the next start. A game goes on only if its place was saved.
- With a script in place of the buttons, time only passes on `wait`, and the menus only see what happened in the
  background on `settle`. So the same script always gives the same pictures.

# Nintendo 64 without the menus

The menus play Nintendo 64 games in a libretro emulator, like all other games: Mupen64Plus-Next, with the same speed patches carried over. It is built with the others by [`../frontend/build.sh`](../frontend/build.sh), and needs the Mesa from this folder's build and the lists in `shaders/`.

Here is the program without the menus, which all measurements below were made with. A self-contained `n64/` folder with [Mupen64Plus](https://mupen64plus.org), its graphics plugin [GLideN64](https://github.com/gonetz/GLideN64) and a small Mesa, tuned for the RG34XX SP.

## Build

In an Ubuntu 26.04 arm64 container, with this folder at `/s` and an output folder at `/out` (the main [README](../../README.md#build-an-image) has the commands):

1. `build.sh deps`, `build.sh sources`, `build.sh build`
2. `mesa.sh deps`, `mesa.sh source_`, `mesa.sh tools`, `mesa.sh driver`
3. `build.sh bundle`

`sources` gets each part at a fixed commit and applies `patches/PART/*.patch` in order of name.

## Run

`/opt/n64/n64 /games/roms/n64/ROM`; the Menu button exits. The menus' emulator has the same settings, in `../frontend/src/emulator_settings.rs`: change both.

Saves go to `/games/saves/n64`. When the menus start a game for the first time, they use what is there; after that they keep the game's saves in `/games/saves/n64/GAME`, and neither sees what the other saved since. Saves from before the games drive are copied at the next start of a game with `n64`.

## Speed

Measured with this program. The menus' emulator has not been measured on the handheld yet, and is built without the compiler profile below.

Pictures per second with the speed limit off, off-screen:

| Scene | Needed for real time | Now | Before the texture and shader round |
|---|---|---|---|
| Perfect Dark, first mission | 14.9 | 32.8 | 31.8 |
| Perfect Dark, intro | not measured | 171.7 | 89.5 |
| Conker's Bad Fur Day, inn in the rain | 14.7 | 19.9 | 19.6 |
| Zelda: Ocarina of Time, title ride | about 20 | 54.6 | 48.7 |
| Harvest Moon 64, intro | not measured | 158.7 | 140.8 |

Zelda's Kokiri Forest reached 54.7 before that round and has not been measured since.

What made the difference:

- Settings: `ThreadedVideo`, `EnableFragmentDepthWrite=False`, `EnableLegacyBlending`, `EnableInaccurateTextureCoordinates` (edges move by less than a pixel) and, on the real screen, `BufferSwapMode=1`. Give on/off settings as `True` or `False`: Mupen64Plus ignores `=1`.
- `patches/gliden64/0002-speed.patch` and a compiler profile recorded from gameplay (`profile.tgz`, made by `train.sh`): 12% in Conker's inn, 1% in Perfect Dark.
- `patches/core/0001-skip-repeat-checks.patch`: 4% in Conker's inn, nothing in Perfect Dark.
- `patches/gliden64/0003-hardware-filter.patch`: the graphics chip smooths textures itself, with one read instead of four and a calculation. Same pictures. In Perfect Dark's first mission on the screen, the chip's load fell from 46% to 23%.

Against gaps in the sound: `patches/core/0002-sound-sets-pace.patch` and a larger sound buffer (`PRIMARY_BUFFER_TARGET=4096`).

Against freezes: compiling a new shader takes about 70 ms, and it used to stop the game.

- `patches/gliden64/0004-keep-shaders.patch` compiles every shader a game has needed before, on this handheld, before it starts, and saves the list whenever one is added (in `/root/.n64/.cache`), so switching the handheld off loses nothing. Every game starts without a list and builds its own as it is played; none come with the emulator, as games share hardly any (five games: 108 shaders, 9 of them in more than one).
- `patches/gliden64/0005-shader-threads.patch` compiles on all four cores at start: 1.3 s for Zelda's 57 shaders the first time (4.7 s before) and 0.2 s after that (1.0 s before) while Mesa's shader cache was on. It is off now, so every start is like the first: with only some of a game's shaders in the cache, Mesa crashed. During play it compiles in the background, and whatever needs the new shader stays invisible until it is ready, usually for less than 0.1 s. To make the game wait instead, turn `AsyncShaderCompilation` off.

- `patches/gliden64/0006-no-8-bit-fill.patch` is for Yoshi's Story, which stuttered whenever the background scrolled. The game puts the background together in a buffer with 8 bit pixels. GLideN64 filled each new one from the N64's memory as if it had 32 bit pixels: a wrong picture that was thrown away, at about 13 ms each. Measured with the libretro emulator on the handheld, 28 s through the first level at normal speed: 9 steps took longer than 16.7 ms (105 before) and 3 longer than 33 ms (55 before). A step took 3.8 ms on average (6.0 before). Conker's Bad Fur Day, Harvest Moon 64, Zelda and Perfect Dark run as fast as before, with the same pictures. The standalone emulator has the same mistake; there the patch was only compiled, not played.

Each of these patches has its counterpart in `../frontend/patches/n64_gliden64/`: a change that both need goes into both.

`patches/core/0003-graphics-thread.patch` prepares each picture on a CPU core of its own while the game goes on, as the N64 did. It is on, with `Core[GraphicsThread]=8500`: how long, in microseconds, the game believes drawing takes. If a game misbehaves, try it with `n64 ROM --set 'Core[GraphicsThread]=0'`, which turns it off. Off-screen it made Conker's Bad Fur Day 4 to 35% faster (mostly 10 to 25%) and Zelda 4 to 10%. A longer time isn't better: at 15000 Harvest Moon 64 dropped from 30 to 22 pictures a second. Save states work and can be exchanged with the normal way of drawing. It made no measurable difference to the battery at normal game speed, but that could only be judged from how far the battery voltage dips: `battery/current_now` shows the charging current only, and the power chip's Linux driver has no reading for discharge. It was tested with the four games above only. In games whose drawing lists wait for the game (some by Boss Game Studios), it is meant to turn itself off; that part was only tried with a faked list.

When comparing speeds, add `--set Core[RandomizeInterrupt]=False`. Otherwise every run plays a little differently, and the same frame numbers show different scenes.

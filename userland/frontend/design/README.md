# Design

What the menus were made from: the owner's design and the photos of the consoles. [`docs/DESIGN.md`](../docs/DESIGN.md) says where the menus differ from the design. Pictures of the menus are in [`approved-screens/`](../approved-screens).

| Folder | What it holds |
|---|---|
| `source/` | The design itself, clickable: "Emulator Front End" on claude.ai, version 1798484225-cc03 of 2026-12-27, as Claude exports it |
| `photos/` | The photos of the consoles, in the public domain. `SOURCES.txt` says where each is from |
| `tiles/` | The consoles as they are in the design, 320x176 |

## Click through the design

In this folder:

```sh
python3 -I -m http.server --bind 127.0.0.1 --directory source
```

Then open <http://127.0.0.1:8000/Main.dc.html>, or another file that [`source/README.md`](source/README.md) lists. Opened straight from the folder, or on GitHub, they look empty: `Main.dc.html` holds every screen, the others only say at which one to start, and a script in `source/_runtime/` draws them. That script is Claude's, and React; Claude puts both in the export.

`source/` is what **Share › Export › ZIP** ("Entire project") makes. When the design changes on claude.ai, replace it with a new export, and the version above too.

## From photo to console tile

Needs Python with Pillow. In this folder:

```sh
./cut.py /tmp/consoles                                       # cut out of the photo
./art.py /tmp/consoles                                       # reduced to a few tones and coloured
python3 ../src/draw/consoles/make.py /tmp/consoles/tiles     # the pictures that go into the menus
```

The last step replaces the pictures in `src/draw/consoles/`. `tiles/` came from slightly different copies of the photos, so what the scripts make differs from it a little.

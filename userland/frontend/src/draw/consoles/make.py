#!/usr/bin/env python3
"""Makes the pictures of the consoles on the home screen, with the shade that the text on them needs.

Usage: make.py FOLDER, with FOLDER/ID.png for each console, 320x176. Needs Pillow. The pictures are in the repository,
so this only has to run again when the design changes."""

import pathlib
import sys

from PIL import Image

SIZE = (160, 88)
SHADE = (12, 14, 19)
CONSOLES = "nes snes gen gb gba n64 gg psx gbc sms scd 32x tg16 a26 lynx ngpc ws vb".split()


def between(place, stops):
    """The opacity at a place, from (place, opacity) pairs."""
    for (start, first), (end, last) in zip(stops, stops[1:]):
        if place < end:
            return first + (last - first) * max(0, place - start) / (end - start)
    return stops[-1][1]


def shaded(pixel, opacity):
    return tuple(round(light + (dark - light) * opacity) for light, dark in zip(pixel, SHADE))


def tile(photo):
    picture = photo.convert("RGB").resize(SIZE, Image.LANCZOS)
    for y in range(SIZE[1]):
        for x in range(SIZE[0]):
            left = between(x + 0.5, [(0, 0.6), (SIZE[0] * 0.6, 0)])
            top = between(y + 0.5, [(0, 0.7), (26, 0.55), (46, 0)])
            pixel = shaded(shaded(picture.getpixel((x, y)), left), top)
            picture.putpixel((x, y), pixel)
    return picture


photos = pathlib.Path(sys.argv[1])
for console in CONSOLES:
    made = tile(Image.open(photos / f"{console}.png"))
    made.save(pathlib.Path(__file__).with_name(f"{console}.png"), optimize=True)

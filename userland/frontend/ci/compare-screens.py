#!/usr/bin/env python3
"""Compares screenshots with the approved ones, pixel by pixel.
   compare-screens.py TAKEN APPROVED                 fails if any differ, are new or are missing
   compare-screens.py TAKEN APPROVED --approve NAME...   copies these to the approved ones; look at them first
   compare-screens.py --self-test
Pixels are compared rather than files, so that another way of packing the same picture does not matter."""
import os, shutil, struct, sys, tempfile, zlib
from concurrent.futures import ProcessPoolExecutor


def unfilter(kind, line, above, size):
    """Undoes one of PNG's five line filters, in place."""
    for i in range(len(line)):
        left = line[i - size] if i >= size else 0
        up = above[i]
        corner = above[i - size] if i >= size else 0
        if kind == 1: guess = left
        elif kind == 2: guess = up
        elif kind == 3: guess = (left + up) // 2
        elif kind == 4: guess = min((left, up, corner), key=lambda near: abs(left + up - corner - near))
        else: raise ValueError(f"unknown filter {kind}")
        line[i] = (line[i] + guess) & 255


def pixels(path):
    """Width, height and RGB bytes of a PNG with 8 bits a channel, no transparency and no interlacing."""
    with open(path, "rb") as file: data = file.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n": raise ValueError("not a PNG")
    at, packed, header = 8, b"", None
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + length]
        if kind == b"IHDR": header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT": packed += body
        at += length + 12
    if header is None or header[2:4] != (8, 2) or header[6]: raise ValueError("not a plain RGB picture")
    width, height = header[:2]
    raw, stride, out = zlib.decompress(packed), width * 3, bytearray()
    if len(raw) != (stride + 1) * height: raise ValueError("cut short")
    above = bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        line = bytearray(raw[start + 1:start + 1 + stride])
        if raw[start]: unfilter(raw[start], line, above, 3)
        out += line
        above = line
    return width, height, bytes(out)


def difference(taken, approved):
    """What differs between two pictures, or None."""
    try: new, old = pixels(taken), pixels(approved)
    except (ValueError, struct.error, zlib.error) as error: return f"cannot be read: {error}"
    if new[:2] != old[:2]: return f"is {new[0]}x{new[1]}, approved is {old[0]}x{old[1]}"
    if new[2] == old[2]: return None
    changed = [i // 3 for i in range(0, len(new[2]), 3) if new[2][i:i + 3] != old[2][i:i + 3]]
    columns = [i % new[0] for i in changed]
    return (f"differs in {len(changed)} pixels, columns {min(columns)} to {max(columns)}, "
            f"rows {changed[0] // new[0]} to {changed[-1] // new[0]}")


def names(folder):
    return {name[:-4] for name in os.listdir(folder) if name.endswith(".png")} if os.path.isdir(folder) else set()


def problems(taken, approved):
    new, old = names(taken), names(approved)
    if not new: return [f"no screenshots in {taken}"]
    found = [f"{name} has never been approved" for name in sorted(new - old)]
    found += [f"{name} was not taken" for name in sorted(old - new)]
    both = sorted(new & old)
    # Unpacking a picture that has changed takes most of a second. Half of the processor is left for everything else.
    workers = max(1, (os.cpu_count() or 2) // 2)
    with ProcessPoolExecutor(min(workers, len(both) or 1)) as pool:
        differences = pool.map(difference, [f"{taken}/{name}.png" for name in both], [f"{approved}/{name}.png" for name in both])
        found += [f"{name} {what}" for name, what in zip(both, differences) if what]
    return found


def self_test():
    def png(path, width, rows, kind=0):
        def chunk(name, body): return struct.pack(">I", len(body)) + name + body + struct.pack(">I", zlib.crc32(name + body))
        raw = b"".join(bytes([kind]) + row for row in rows)
        with open(path, "wb") as file:
            file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, len(rows), 8, 2, 0, 0, 0))
                       + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
    with tempfile.TemporaryDirectory() as top:
        taken, approved = top + "/taken", top + "/approved"
        os.mkdir(taken), os.mkdir(approved)
        assert problems(taken, approved) == [f"no screenshots in {taken}"]
        png(taken + "/a.png", 2, [b"\1\2\3\4\5\6", b"\7\7\7\7\7\7"])
        assert problems(taken, approved) == ["a has never been approved"]
        # The same picture with each filter: rows are stored as differences from a guess
        for kind, rows in [(1, [b"\1\2\3\3\3\3", b"\7\7\7\0\0\0"]), (2, [b"\1\2\3\4\5\6", b"\6\5\4\3\2\1"]),
                           (3, [b"\1\2\3\4\4\5", b"\7\6\6\2\1\1"]), (4, [b"\1\2\3\3\3\3", b"\6\5\4\0\0\0"])]:
            png(approved + "/a.png", 2, rows, kind)
            assert problems(taken, approved) == [], (kind, problems(taken, approved))
        png(approved + "/a.png", 2, [b"\1\2\3\4\5\6", b"\7\7\7\7\7\x08"])
        assert problems(taken, approved) == ["a differs in 1 pixels, columns 1 to 1, rows 1 to 1"]
        png(approved + "/a.png", 1, [b"\1\2\3"])
        assert problems(taken, approved) == ["a is 2x2, approved is 1x1"]
        shutil.copy(taken + "/a.png", approved + "/a.png"), shutil.copy(taken + "/a.png", approved + "/b.png")
        assert problems(taken, approved) == ["b was not taken"]
    print("compare-screens: OK")


def main(arguments):
    if arguments == ["--self-test"]: return self_test()
    if len(arguments) < 2 or (len(arguments) > 2 and arguments[2] != "--approve"): sys.exit(__doc__)
    taken, approved = arguments[:2]
    if len(arguments) > 2:
        os.makedirs(approved, exist_ok=True)
        for name in arguments[3:]: shutil.copy(f"{taken}/{name}.png", f"{approved}/{name}.png")
        return
    found = problems(taken, approved)
    if found: sys.exit("\n".join(found))


if __name__ == "__main__":
    main(sys.argv[1:])

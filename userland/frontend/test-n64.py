#!/usr/bin/env python3
"""Plays a Nintendo 64 game from the built menus, without a screen, and checks its pictures, saves and save states.
   test-n64.py FRONTEND LIBRARIES [KEEP-DIR]
FRONTEND is the folder that build.sh made, with the emulator in it. LIBRARIES has the loader and Mesa, as /opt/n64/lib.
For arm64 Linux with a /dev/dri/card*: a virtual machine's is enough, as Mesa then draws with the processor. So this says
nothing about speed. The game is made by tests/n64-game.py, which says what it shows."""
import hashlib, os, struct, subprocess, sys, tempfile, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
FRONTEND, LIBRARIES = map(os.path.abspath, sys.argv[1:3])
TOP = os.path.abspath(sys.argv[3]) if len(sys.argv) > 3 else tempfile.mkdtemp()
ROM, SAVES, SHOTS = TOP + "/games/roms/n64/Test Game (U).z64", TOP + "/games/saves/n64", TOP + "/shots"
STATES = SAVES + "/Test Game/states/Test Game (U)"
NOW = 1798122600
BLUE, YELLOW, GREEN, WHITE = (0, 0, 74), (255, 255, 0), (0, 255, 0), (255, 255, 255)
failures = 0


def check(name, is_right, detail=""):
    global failures
    failures += not is_right
    print(("PASS " if is_right else "FAIL ") + name + ("" if is_right else f"\n     {detail}"), flush=True)


def run(script):
    """Buttons by their names; other commands as `wait=500` or `hold=UP=500`."""
    commands = [word.replace("=", " ") if "=" in word or word == "settle" else f"key {word}" for word in script.split()]
    environment = dict(os.environ, RG_GAMES=TOP + "/games", RG_ROOT=FRONTEND, RG_SHOTS=SHOTS, RG_CACHE="true", RG_WIFI="true",
                       RG_BLUETOOTH="true", RG_BLUETOOTH_STATE=TOP + "/none", RG_LISTS=TOP + "/none", RG_CLOCK="true", RG_ABOUT="true",
                       RG_CHIP_LIBRARIES=LIBRARIES, RG_SYSTEM=TOP + "/system", RG_BATTERY="72", RG_NOW=str(NOW), TZ="UTC")
    result = subprocess.run([FRONTEND + "/frontend"], input="\n".join(commands) + "\n", capture_output=True, text=True, env=environment,
                            timeout=120)
    if result.returncode:
        check("the menus go on", False, result.stderr[-1500:])
    # This cartridge has no copy protection chip that is known, and Mesa looks for a chip first.
    usual = "VMware: No 3D enabled", "MESA-", "Unknown CIC type"
    return "\n".join(line for line in result.stderr.splitlines() if not any(word in line for word in usual))


def picture(name):
    """The rows of a screenshot, three bytes for each dot."""
    with open(f"{SHOTS}/{name}.png", "rb") as file:
        data, place, packed = file.read(), 8, b""
    while place < len(data):
        size, kind = struct.unpack(">I4s", data[place:place + 8])
        content = data[place + 8:place + 8 + size]
        if kind == b"IHDR":
            width, height, _, colour = struct.unpack(">IIBB", content[:10])
        packed += content if kind == b"IDAT" else b""
        place += size + 12
    step = {2: 3, 6: 4}[colour]
    raw, rows, before = zlib.decompress(packed), [], bytearray(width * step)
    for y in range(height):
        start = y * (width * step + 1)
        way, row = raw[start], bytearray(raw[start + 1:start + 1 + width * step])
        for i in range(len(row)):
            left, up, corner = row[i - step] if i >= step else 0, before[i], before[i - step] if i >= step else 0
            nearest = min((left, up, corner), key=lambda value: abs(left + up - corner - value))
            row[i] = row[i] + [0, left, up, (left + up) // 2, nearest][way] & 255
        rows.append(bytes(b for i in range(0, len(row), step) for b in row[i:i + 3]))
        before = row
    return rows


def dot(rows, x, y):
    """The colour at a place on the game's own screen, which is 320 by 240 dots. It is shown twice as large, 40 dots in."""
    x, y = 40 + 2 * x, 2 * y
    return tuple(rows[y][3 * x:3 * x + 3])


def square(name):
    """Where the textured square is. The first seconds of a game have a bar over the lowest part."""
    rows = picture(name)
    known = [BLUE, YELLOW, GREEN, WHITE]
    places = [(x, y) for y in range(20, 210, 2) for x in range(10, 300, 2) if dot(rows, x, y) not in known]
    return min(places, default=None)


def ending(kind):
    return sorted(name for name in os.listdir(STATES) if name.endswith(kind)) if os.path.isdir(STATES) else []


def make_games():
    for folder in os.path.dirname(ROM), SAVES, SHOTS, TOP + "/system":
        os.makedirs(folder, exist_ok=True)
    subprocess.run([sys.executable, HERE + "/../../tests/n64-game.py", ROM], check=True)
    with open(ROM, "rb") as file:
        checksum = hashlib.md5(file.read()).hexdigest().upper()
    # What the standalone Mupen64Plus left, when all games shared a folder: the square's place.
    with open(f"{SAVES}/any name-{checksum[:8]}.eep", "wb") as file:
        file.write(struct.pack(">II", 40, 60).ljust(2048, b"\0"))


def playing():
    said = run("A A A wait=4500 shot=1-start hold=RIGHT=480 wait=100 shot=2-right START wait=500 MENU shot=3-paused DOWN A shot=4-saved B "
               "hold=DOWN=480 wait=100 shot=5-down MENU DOWN DOWN A shot=6-pick A wait=200 shot=7-loaded MENU DOWN DOWN DOWN A settle")
    check("the emulator has nothing to complain about", not said, said[-1500:])
    rows = picture("1-start")
    check("the picture is there", (dot(rows, 5, 5), dot(rows, 160, 120), dot(rows, 34, 225)) == (BLUE, YELLOW, GREEN),
          [dot(rows, 5, 5), dot(rows, 160, 120), dot(rows, 34, 225)])
    check("a save of the standalone program is used", square("1-start") == (40, 60), square("1-start"))
    x, y = square("2-right") or (0, 0)
    check("a button moves it", 80 <= x <= 120 and y == 60, (x, y))
    check("time goes on after a pause", square("5-down") > (x, 80) and square("5-down")[0] == x, square("5-down"))
    check("a save state brings it back", square("7-loaded") == (x, y), square("7-loaded"))
    with open(f"{SAVES}/Test Game/Test Game (U).srm", "rb") as file:
        memory = file.read()
    check("the cartridge's memory is kept", memory[:8] == struct.pack(">II", x, y) and len(memory) == 296960, memory[:8])
    names = [f"0001-d1-{NOW}-n64_gliden64.state", f"0002-d1-{NOW}-n64_gliden64.auto.state"]
    check("both states are there, with their pictures", (ending(".state"), len(ending(".jpg"))) == (names, 2), os.listdir(STATES))
    return x, y


def going_on(place):
    run("A A A wait=200 shot=8-continued hold=DOWN=480 MENU DOWN DOWN DOWN DOWN A")
    check("the game goes on where it was left", square("8-continued") == place, (square("8-continued"), place))
    run("A UP A wait=500 shot=9-from-start hold=A=100 shot=10-after MENU DOWN DOWN DOWN DOWN A")
    check("from the start, the cartridge's memory counts", square("9-from-start") == place, square("9-from-start"))


def buttons():
    """Each button lights the cell with its own number."""
    cells = {"A": 0, "B": 1, "L2": 2, "START": 3, "UP": 4, "DOWN": 5, "LEFT": 6, "RIGHT": 7, "L1": 10, "R1": 11, "X": 12, "Y": 14}
    for name, cell in cells.items():
        # The screenshot comes while it is down: the picture stays until the next step.
        run(f"A UP A wait=300 hold={name}=300 shot=button-{name} MENU DOWN DOWN DOWN DOWN A")
        rows = picture(f"button-{name}")
        lit = [i for i in range(16) if dot(rows, 38 + 16 * i, 12) == WHITE]
        check(f"{name} is where the game looks for it", lit == [cell], lit)


make_games()
going_on(playing())
buttons()
print(f"{failures} failed; pictures are in {SHOTS}")
sys.exit(failures > 0)

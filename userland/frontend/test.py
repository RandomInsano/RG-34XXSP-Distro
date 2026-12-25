#!/usr/bin/env python3
"""Presses the buttons of the built front end, without a screen, and checks what it did to the games drive.
   test.py FRONTEND RG-CACHE [KEEP-DIR]     run in the build container, after build.sh bundle
FRONTEND is the built folder, RG-CACHE the script from the root filesystem. Every game is made up here,
apart from one small Game Boy program from mGBA's own tests. Screens are kept in KEEP-DIR/shots."""
import glob, os, random, re, shutil, subprocess, sys, tempfile, threading, time, zipfile
front, tool = os.path.abspath(sys.argv[1]), sys.argv[2]
top = os.path.abspath(sys.argv[3]) if len(sys.argv) > 3 else tempfile.mkdtemp()
shutil.rmtree(top, ignore_errors=True)
bad = 0
def check(name, ok, detail=""):
    global bad; bad += not ok
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"\n     {detail}"), flush=True)

# ---- reading names ----
def names(*l):
    out = subprocess.run([front + "/frontend", "names"], input="\n".join(l) + "\n", capture_output=True, text=True).stdout
    return [x.split("|") for x in out.splitlines()]
for name, title, label, kind, disc in [
    ("Legend of Zelda, The - Ocarina of Time (U) (V1.2) [!]", "The Legend of Zelda - Ocarina of Time", "USA, version 1.2", 0, 0),
    ("Mother 3 (J) [T+Eng1.3_Tomato]", "Mother 3", "English translation", 1, 0),
    ("Mother 3 (J) [T-Eng1.2]", "Mother 3", "English translation, older", 1, 0),
    ("Final Fantasy VII (USA) (Disc 2)", "Final Fantasy VII", "USA", 0, 2),
    ("Game (Europe) (En,Fr,De) (Rev 1)", "Game", "Europe, revision 1", 0, 0),
    ("Game (Japan, USA) (Rev A)", "Game", "Japan and USA, revision A", 0, 0),
    ("Game (U) [b1]", "Game", "USA, bad dump", 3, 0), ("Game (U) [h1C]", "Game", "USA, hacked", 2, 0),
    ("Game (U) [hIR00]", "Game", "USA, intro removed", 2, 0), ("Game (U) [t1][b2]", "Game", "USA, cheat menu, bad dump", 3, 0),
    ("Kirby (U) (PRG1) [!]", "Kirby", "USA, revision 1", 0, 0), ("Game (USA) (Limited Edition)", "Game", "USA, Limited Edition", 0, 0),
    ("Conker's Bad Fur Day", "Conker's Bad Fur Day", "Unknown region", 0, 0), ("Game (", "Game", "Unknown region", 0, 0), ("(", "(", "Unknown region", 0, 0)]:
    r = names(name)[0]
    check("reads " + name, r[:2] == [title, label] and r[2:4] == [str(kind), str(disc)], r)
r = names("A (J)", "A (E) (M3)", "A (E)", "A (J) [T+Fre]", "A (Europe) (Es,It)", "A (France)")
check("languages", [int(x[4], 16) for x in r] == [1 << 7, 0b1101, 1, 1 << 2, 0b10010, 1 << 2], [x[4] for x in r])

# ---- a games drive ----
games, shots = top + "/games", top + "/shots"
random.seed(1)
def data(mb): return random.randbytes(int(mb * 1e6))
def zipped(path, files):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for n, d in files.items(): z.writestr(n, d)
def seven(path, files):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with tempfile.TemporaryDirectory() as t:
        for n, d in files.items():
            os.makedirs(os.path.dirname(f"{t}/{n}") or t, exist_ok=True); open(f"{t}/{n}", "wb").write(d)
        subprocess.run(["7z", "a", "-mx1", path, "."], cwd=t, check=True, stdout=subprocess.DEVNULL)
os.makedirs(shots); os.makedirs(games + "/saves"); os.makedirs(games + "/cache")
gb = open(next(iter(sorted(glob.glob("/work/mgba/cinema/gb/acid/**/*.gb*", recursive=True) + glob.glob("/work/mgba/cinema/gb/**/*.gb", recursive=True)))), "rb").read()
roms = games + "/roms"
seven(roms + "/gb/Test Card.7z", {"Test Card (E) [!].gb": gb, "Test Card (U) (V1.0) [!].gb": gb, "Test Card (U) (V1.1) [!].gb": gb,
    "Test Card (J) [T+Spa].gb": gb, "Test Card (U) [b1].gb": gb[:9000], "read me.txt": b"hello"})
for i, t in enumerate(["Alpha Quest", "Beetle Run", "Copper Mine", "Comet", "Dune Racer", "Ember", "Frog Hop, The", "Giant's Keep", "Harbor", "Isle of Sand", "2 Player Chess"]):
    zipped(f"{roms}/snes/{t} (U) [!].zip", {f"{t} (U) [!].sfc": data(0.5)})
zipped(roms + "/snes/Nihongo Story (J) [!].zip", {"Nihongo Story (J) [!].sfc": data(0.5)})
zipped(roms + "/snes/Broken (U).zip", {"Broken (U).sfc": data(0.5)})
s = bytearray(open(roms + "/snes/Broken (U).zip", "rb").read()); s[200000:200100] = bytes(100); open(roms + "/snes/Broken (U).zip", "wb").write(s)
zipped(roms + "/snes/Evil (U).zip", {"../../../evil.sfc": data(0.1)})
for d in 1, 2, 3:
    n = f"Long Journey (USA) (Disc {d})"
    seven(f"{roms}/psx/{n}.7z", {n + ".cue": f'FILE "{n}.bin" BINARY\n'.encode(), n + ".bin": data(8)})
os.makedirs(roms + "/nes"); open(roms + "/nes/Loose Cart (USA).nes", "wb").write(data(0.04)); open(roms + "/nes/._Loose Cart (USA).nes", "wb").write(b"x")
os.makedirs(roms + "/unknownthing"); open(roms + "/unknownthing/x.zip", "wb").write(b"x")

# rg-cache with a pretend card: 30 MB for unpacked games
fake = top + "/rg-cache"
s = open(tool).read()
s = re.sub(r"(?m)^CACHE=.*", f"CACHE={games}/cache", s)
s = re.sub(r"(?m)^SHARE=.*", f"SHARE={top}/share", s)
s = re.sub(r"(?s)limit_kib\(\) \{.*?\n\}", "limit_kib() { echo $((240000 / $(share))); }", s, count=1)
open(fake, "w").write(s); os.chmod(fake, 0o755)

env = dict(os.environ, RG_GAMES=games, RG_SHOTS=shots, RG_CACHE=fake, RG_BATTERY="72", RG_SILENT="1", TZ="UTC")
def play(script, timeout=60, **more):
    """k: keys; other lines as they are"""
    lines = []
    for w in script.split():
        lines += [w.replace("=", " ", 1)] if "=" in w else [f"key {w}"]
    p = subprocess.run([front + "/frontend"], input="\n".join(lines) + "\n", capture_output=True, text=True, timeout=timeout, env=dict(env, **more))
    if p.returncode or "Sanitizer" in p.stderr or p.stderr: print("     said:", p.returncode, p.stderr[-1500:])
    return p.returncode
def read(path, mode="r"):
    try: return open(games + path, mode).read()
    except OSError: return ""
def state(): return read("/saves/frontend.txt")
def cached_in(f): return sorted(os.listdir(games + "/cache/" + f)) if os.path.isdir(games + "/cache/" + f) else []
def cached(): return sorted(os.path.relpath(p, games + "/cache") for p in glob.glob(games + "/cache/*/*"))

r = play("wait=1500 shot=01-home DOWN shot=02-home-down X shot=03-storage-empty B Y shot=04-settings A shot=05-languages")
check("starts and stops", r == 0)
lib = open(roms + "/.library").read()
check("library is remembered", lib.startswith("library 1\n") and "Test Card (U) (V1.1) [!].gb" in lib and "read me" not in lib and "._" not in lib, lib[:400])
check("folders are made for each console", os.path.isdir(roms + "/lynx") and os.path.isdir(games + "/bios"))

# Consoles, two to a column: NES, Super Nintendo / Game Boy, PlayStation. Once a game is ready, the row of
# tiles above them is where home starts.
r = play("wait=300 DOWN A shot=10-snes RIGHT RIGHT DOWN shot=11-snes-down UP UP shot=12-letters RIGHT RIGHT RIGHT A shot=13-letter-chosen DOWN A shot=14-game A wait=1500 shot=15-unpacked B shot=16-back")
check("unpacks a zip", cached() == ["snes/Beetle Run"] and len(read("/cache/snes/Beetle Run/1/Beetle Run (U) [!].sfc", "rb")) == 500000, cached())
check("a whole game says which version it is", read("/cache/snes/Beetle Run/.version") == "Beetle Run (U) [!]")

r = play("wait=300 DOWN RIGHT A shot=20-gb A shot=21-gb-game A shot=22-picker wait=1500 UP shot=23-picker-up DOWN A shot=24-chosen DOWN shot=25-rows A Y RIGHT shot=26-translations A shot=27-swap B B B")
check("the best version is unpacked from a solid archive", read("/cache/gb/Test Card/.version") == "Test Card (U) (V1.1) [!]" and
    read("/cache/gb/Test Card/1/Test Card (U) (V1.1) [!].gb", "rb") == gb, cached())

# The game is the newest, so it is the first tile
r = play("wait=300 A shot=30-ready A wait=1200 shot=31-play MENU shot=32-paused DOWN A shot=33-saved wait=1100 A UP A wait=4200 shot=34-bar-gone MENU DOWN DOWN DOWN A wait=300 shot=35-continue A shot=36-saves A wait=700 shot=37-continued MENU DOWN DOWN DOWN A", RG_BATTERY="4")
st = sorted(glob.glob(games + "/saves/gb/Test Card/states/Test Card (U) (V1.1) _*_/*")) + sorted(glob.glob(glob.escape(games + "/saves/gb/Test Card/states/Test Card (U) (V1.1) [!]") + "/*"))
check("saves states with pictures", len([x for x in st if x.endswith(".state")]) == 2 and len([x for x in st if x.endswith(".jpg")]) == 2, st)

# Replace the version, then another emulator
r = play("wait=300 A DOWN A UP A shot=40-swap DOWN A wait=1500 shot=41-swapped DOWN DOWN A DOWN shot=42-emulators A shot=43-ask A shot=44-emulator-chosen")
check("another version replaces the old one", read("/cache/gb/Test Card/.version") not in ("", "Test Card (U) (V1.1) [!]"), state())
check("the emulator can be set for one game", "emulator\tgb/Test Card\tmgba" in state(), state())

# Discs
r = play("wait=300 DOWN RIGHT DOWN A shot=50-psx A shot=51-discs-game A wait=2500 shot=52-disc1 DOWN A shot=53-discs DOWN A shot=54-unpacking-2 wait=2500 shot=55-disc2")
check("discs are unpacked one at a time and stay", cached_in("psx/Long Journey") == [".version", "1", "2"] and
    len(read("/cache/psx/Long Journey/2/Long Journey (USA) (Disc 2).bin", "rb")) == 8000000, cached())
r = play("wait=300 DOWN RIGHT DOWN A A DOWN A DOWN shot=56-room A wait=2500 shot=57-disc3")
check("room is made: 30 MB hold three discs and little else", cached_in("psx/Long Journey") == [".version", "1", "2", "3"], cached())

# Failures
r = play("wait=300 DOWN DOWN A DOWN RIGHT RIGHT RIGHT A DOWN shot=60-b A shot=61-broken A wait=1200 shot=62-damaged A shot=63-after")
check("a damaged archive leaves nothing", not any("Broken" in x for x in cached()) and not cached_in(".new"), cached() + cached_in(".new"))
r = play("wait=300 DOWN DOWN A DOWN RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT A DOWN RIGHT A shot=64-evil A wait=1200 shot=65-evil-after")
check("nothing is written outside the folder", glob.glob(top + "/**/evil.sfc", recursive=True) == [games + "/cache/snes/Evil/1/evil.sfc"], glob.glob(top + "/**/evil.sfc", recursive=True))

# Remove: becomes a faded tile and can come back
r = play("wait=300 X shot=70-storage X shot=71-removed B UP shot=72-ghost")
check("removed games are remembered", "cleared\t" in state(), state())
# Settings
r = play("wait=300 Y DOWN RIGHT shot=80-cache DOWN DOWN DOWN DOWN DOWN DOWN DOWN DOWN shot=81-settings-end B DOWN A Y X shot=82-all-languages B shot=83-all-games")
check("the cache share can be set", open(top + "/share").read().strip() == "4", os.listdir(top))
check("all languages", re.search(r"setting\tlanguages\t\n", state()) is not None, state())
# Files taken away while it was off
shutil.rmtree(roms + "/snes")
r = play("wait=1500 shot=90-without-snes")
check("games that are gone disappear", "snes" not in open(roms + "/.library").read())
shutil.rmtree(roms)
r = play("wait=1500 shot=91-empty")
check("an empty drive is fine", r == 0)
print("shots in", shots)
here = os.path.dirname(os.path.abspath(__file__))
r = subprocess.run([sys.executable, here + "/ci/compare-screens.py", shots, here + "/approved-screens"], capture_output=True, text=True)
check("screens look as approved", r.returncode == 0, r.stderr)
sys.exit(bool(bad))

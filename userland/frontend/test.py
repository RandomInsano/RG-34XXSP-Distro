#!/usr/bin/env python3
"""Presses the buttons of the built menus, without a screen, and checks what that did to the games drive.
   test.py [KEEP-DIR]     runs on this computer: macOS or Linux, with cargo, 7z (or 7zz) and sh
Every game is made up here. Screenshots are kept in KEEP-DIR/shots and compared with approved-screens."""
import glob, json, os, pathlib, random, re, shutil, signal, struct, subprocess, sys, tempfile, time, zipfile, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
TOP = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else tempfile.mkdtemp()
GAMES, SHOTS, ROOT = TOP + "/games", TOP + "/shots", TOP + "/frontend"
ROMS, CACHE = GAMES + "/roms", GAMES + "/cache"
NOW = 1798122600  # 24 December 2026, 14:30
failures = 0


def check(name, is_right, detail=""):
    global failures
    failures += not is_right
    print(("PASS " if is_right else "FAIL ") + name + ("" if is_right else f"\n     {detail}"), flush=True)


# ---- a games drive ----
def data(megabytes):
    return random.randbytes(int(megabytes * 1e6))


def write(path, content):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as file:
        file.write(content)


def zipped(path, files):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, content in files.items():
            archive.writestr(name, content)


def seven(path, files):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tool = shutil.which("7zz") or shutil.which("7z")
    with tempfile.TemporaryDirectory() as folder:
        for name, content in files.items():
            write(f"{folder}/{name}", content)
        subprocess.run([tool, "a", "-mx1", path, "."], cwd=folder, check=True, stdout=subprocess.DEVNULL)


def picture(color, width=128):
    """A PNG file with stripes."""
    def chunk(kind, content):
        return struct.pack(">I", len(content)) + kind + content + struct.pack(">I", zlib.crc32(kind + content))
    rows = b"".join(b"\0" + bytes(v // (1 + y // 16 % 2) for v in color) * width for y in range(128))
    size = struct.pack(">IIBBBBB", width, 128, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", size) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def make_games():
    # The emulator for the tests plays any file that starts like this.
    card = b"GAME" + data(0.03)
    names = ["(E) [!]", "(U) (V1.0) [!]", "(U) (V1.1) [!]", "(J) [T+Spa]", "(U) [b1]"]
    files = {f"Test Card {name}.gb": card + name.encode() for name in names}
    seven(ROMS + "/gb/Test Card.7z", {**files, "read me.txt": b"hello"})
    snes = ["Alpha Quest", "Beetle Run", "Copper Mine", "Comet", "Dune Racer", "Ember", "Frog Hop, The",
            "Giant's Keep", "Harbor", "Isle of Sand", "2 Player Chess"]
    for name in snes:
        zipped(f"{ROMS}/snes/{name} (U) [!].zip", {f"{name} (U) [!].sfc": data(3 if name == "Dune Racer" else 0.5)})
    zipped(ROMS + "/snes/Nihongo Story (J) [!].zip", {"Nihongo Story (J) [!].sfc": data(0.5)})
    broken = ROMS + "/snes/Broken (U).zip"
    zipped(broken, {"Broken (U).sfc": data(0.5)})
    with open(broken, "r+b") as file:
        file.seek(200000)
        file.write(bytes(100))
    zipped(ROMS + "/snes/Evil (U).zip", {"../../../evil.sfc": data(0.1)})
    for disc in 1, 2, 3:
        name = f"Long Journey (USA) (Disc {disc})"
        # So that the emulator for the tests plays it.
        cue = f'GAME\nFILE "{name}.bin" BINARY\n'.encode()
        seven(f"{ROMS}/psx/{name}.7z", {name + ".cue": cue, name + ".bin": data(8)})
    write(ROMS + "/nes/Loose Cart (USA).nes", card)
    write(ROMS + "/nes/._Loose Cart (USA).nes", b"x")
    write(ROMS + "/unknownthing/x.zip", b"x")
    for game, color in ("snes/Beetle Run", (240, 90, 60)), ("snes/Ember", (90, 200, 120)), ("gb/Test Card", (90, 120, 240)):
        write(f"{GAMES}/covers/{game}.jpg", picture(color))
    write(f"{GAMES}/covers/snes/Comet.jpg", b"not a picture")
    os.makedirs(CACHE, exist_ok=True)


def make_storage_tool():
    """rg-cache with a pretend card: 30 MB for unpacked games."""
    with open(HERE + "/../../rootfs/overlay/usr/sbin/rg-cache") as file:
        script = file.read()
    script = re.sub(r"(?m)^CACHE=.*", f"CACHE='{CACHE}'", script)
    script = re.sub(r"(?m)^SHARE=.*", f"SHARE='{TOP}/share'", script)
    limit = "limit_kib() { echo $((240000 / $(share))); }"
    script = re.sub(r"(?s)limit_kib\(\) \{.*?\n\}", lambda _: limit, script, count=1)
    script = re.sub(r"(?m)^free_kib\(\) .*", "free_kib() { echo 9000000; }", script)
    write(TOP + "/rg-cache", script.encode())
    os.chmod(TOP + "/rg-cache", 0o755)


def make_wifi_tool():
    """rg-wifi with pretend networks. One takes only a longer password, one never answers, and one hides."""
    heard = [("Maple House", -40, "WPA2-PSK-CCMP"), ("Maple House", -80, "WPA2-PSK-CCMP"), ("Maple House 5G", -60, "WPA2-PSK+SAE-CCMP"),
             ("Corner Cafe", -62, ""), ("NETGEAR47", -70, "WPA2-PSK-CCMP"), ("Upstairs", -75, "WPA2-PSK-CCMP"),
             ("Cedar 12", -85, "WPA2-PSK-CCMP"), ("Office", -50, "WPA2-EAP-CCMP"), ("\\x00\\x00", -50, "")]
    lines = [f"02:00:00:00:00:{place:02}\t2412\t{level}\t[{kind}][ESS]\t{name}" for place, (name, level, kind) in enumerate(heard)]
    write(TOP + "/wifi/heard", ("\n".join(lines) + "\n").encode())
    os.makedirs(TOP + "/wifi/saved")
    script = f"""#!/bin/sh
cd '{TOP}/wifi'
echo "$*" >> asked
case $1 in
on) rm -f off ;;
off) rm -f now; touch off ;;
hear) cat heard ;;
state)
    [ -e off ] && echo "radio off" || echo "radio on"
    for name in $(ls saved); do echo "saved $name"; done
    [ -e refused ] && echo refused
    [ ! -e now ] || printf 'wpa_state COMPLETED\nip_address 10.0.0.2\nssid %s\n' "$(cat now)" ;;
try)
    IFS= read -r password; rm -f now refused; echo "$password" > password
    case $2 in
    {b"Maple House".hex()}) [ ${{#password}} = 9 ] && echo "Maple House" > now || touch refused ;;
    {b"Cedar 12".hex()}) ;;
    *) echo "$2" | sed 's/../\\\\x&/g' > now ;;
    esac
    echo "$2" > trying ;;
keep) mv trying "saved/$(cat trying)" ;;
drop) rm -f refused trying ;;
lose) rm -f "saved/$2" now ;;
esac
"""
    write(TOP + "/rg-wifi", script.encode())
    os.chmod(TOP + "/rg-wifi", 0o755)


HEADPHONES, SPEAKER, PAD, SECOND_PAD, SILENT = [f"00:AA:01:01:00:{place:02}" for place in range(1, 6)]


def make_bluetooth_tool():
    """rg-bluetooth with pretend devices, one of which never answers. Its state is a file while anything is paired."""
    devices = [(HEADPHONES, "headphones", 80, "Cloud Nine"), (SPEAKER, "speaker", "-", "Kitchen speaker"), (PAD, "controller", 45, "Pad 8"),
               (SECOND_PAD, "controller", "-", "Second pad with a very long name that does not fit into one row"), (SILENT, "headphones", "-", "Neighbour")]
    for address, kind, battery, name in devices:
        write(f"{TOP}/bluetooth/all/{address}", f"{kind} STAGE {battery} {name.encode().hex()}\n".encode())
    for folder in "saved", "now":
        os.makedirs(f"{TOP}/bluetooth/{folder}")
    script = f"""#!/bin/sh
cd '{TOP}/bluetooth'
[ "$1" = state ] || echo "$*" >> asked
say() {{
    echo "radio $1"
    [ ! -e looking ] || echo looking
    for address in $(ls all); do
        stage=
        [ ! -e found ] || stage=new
        [ ! -e "saved/$address" ] || stage=saved
        [ ! -e "now/$address" ] || stage=connected
        [ ! "$stage" = connected ] || ! grep -q headphones "all/$address" || echo "volume 6"
        [ -z "$stage" ] || echo "device $address $(sed "s/STAGE/$stage/" "all/$address")"
    done
}}
code=0
case $1 in
on) rm -f off ;;
off) touch off; rm -f now/* looking found ;;
look) touch looking found ;;
leave|still) rm -f looking found ;;
pair|connect)
    rm -f looking
    if [ "$2" = {SILENT} ]; then echo "no answer" >&2; code=1; else touch "saved/$2" "now/$2"; fi ;;
disconnect) rm -f "now/$2" ;;
forget) rm -f "now/$2" "saved/$2" ;;
esac
if [ -e off ]; then rm -f state; [ "$1" != state ] || say off
elif [ -z "$(ls saved)" ] && [ ! -e looking ]; then rm -f state; [ "$1" != state ] || say idle
else say on > new; mv new state; [ "$1" != state ] || cat state
fi
exit $code
"""
    write(TOP + "/rg-bluetooth", script.encode())
    os.chmod(TOP + "/rg-bluetooth", 0o755)


def make_system_tools():
    """rg-clock, which only writes down what it is asked, and rg-about."""
    facts = ["model Anbernic RG34XX SP", "processor Allwinner H700", "memory 2036000", "memory-kind LPDDR4", "screen 1 (NV3052C)",
             "card 127865454592", "free 41200000000", "chip 5c234f18b2607e93", "system rg34xxsp-linux", "linux 7.4.0-rg34xxsp"]
    for name, script in ("rg-clock", f"echo \"$*\" >> '{TOP}/clock'"), ("rg-about", "cat <<END\n" + "\n".join(facts) + "\nEND"):
        write(f"{TOP}/{name}", f"#!/bin/sh\n{script}\n".encode())
        os.chmod(f"{TOP}/{name}", 0o755)


def make_drive_tool():
    """rg-games with a pretend new drive, which only appears once it is set up. With a file `faulty` that fails once."""
    script = f"""#!/bin/sh
cd '{TOP}'
case $1 in
state) echo new ;;
network) [ -e new-drive/ext4 ] ;;
setup)
    echo "progress 0"; echo "progress 42"; echo "$2" >> asked-drive
    [ ! -e faulty ] || {{ rm faulty; exit 1; }}
    mkdir -p new-drive/roms new-drive/saves; touch "new-drive/$2"; echo "progress 100" ;;
esac
"""
    write(TOP + "/rg-games", script.encode())
    os.chmod(TOP + "/rg-games", 0o755)


def build():
    """The built program, in a folder like the one on the handheld."""
    command = ["cargo", "build", "--profile", "quick", "--locked", "--quiet", "--bins", "--example", "test-emulator"]
    subprocess.run(command, cwd=HERE, check=True)
    built = os.environ.get("CARGO_TARGET_DIR", HERE + "/target") + "/quick/"
    os.makedirs(ROOT + "/cores")
    shutil.copy(built + "rg-front", ROOT + "/frontend")
    library = built + "examples/libtest_emulator" + (".dylib" if sys.platform == "darwin" else ".so")
    for emulator in "gambatte", "mgba", "fceumm", "snes9x", "snes9x2010", "pcsx_rearmed":
        shutil.copy(library, f"{ROOT}/cores/{emulator}.so")


def make_downloads():
    """wget with a pretend internet: a folder of files, named by the end of their address."""
    web = TOP + "/web/"
    names = ["Alpha Quest (Europe).png", "Alpha Quest (USA).png", "Copper Mine (USA).png", "Dune Racer (USA).png",
             "Frog Hop, The (USA).png", "Harbor (USA).png"]
    write(web + "master:Named_Boxarts", json.dumps({"tree": [{"path": name, "mode": "100644"} for name in names]}).encode())
    write(web + "Alpha%20Quest%20%28USA%29.png", picture((250, 220, 40), 90))
    write(web + "Copper%20Mine%20%28USA%29.png", b"Alpha Quest (USA).png")
    write(web + "Dune%20Racer%20%28USA%29.png", picture((250, 220, 40))[:300])
    # So wide and high that decoding it would take 14 GB
    write(web + "Harbor%20%28USA%29.png", picture((1, 2, 3)).replace(struct.pack(">II", 128, 128), struct.pack(">II", 60000, 60000)))
    script = f"""#!/bin/sh
for address; do :; done
echo "$address" >> '{TOP}/asked'
exec cat '{web}'"${{address##*/}}" 2>/dev/null
"""
    write(TOP + "/wget", script.encode())
    os.chmod(TOP + "/wget", 0o755)


def start(script, battery=72, **more):
    """Buttons by their names; other commands as `wait=500` or `hold=UP=500`."""
    commands = [word.replace("=", " ") if "=" in word or word == "settle" else f"key {word}" for word in script.split()]
    environment = dict(RG_GAMES=GAMES, RG_GAMES_TOOL=TOP + "/rg-games", RG_ROOT=ROOT, RG_SHOTS=SHOTS, RG_CACHE=TOP + "/rg-cache", RG_WIFI=TOP + "/rg-wifi",
                       RG_BLUETOOTH=TOP + "/rg-bluetooth", RG_BLUETOOTH_STATE=TOP + "/bluetooth/state", RG_LISTS=TOP + "/lists",
                       RG_CLOCK=TOP + "/rg-clock", RG_ABOUT=TOP + "/rg-about",
                       RG_BATTERY=str(battery), RG_NOW=str(NOW), TZ="UTC")
    environment = {**os.environ, **environment, **more}
    process = subprocess.Popen([ROOT + "/frontend"], stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=environment)
    process.stdin.write("\n".join(commands) + "\n")
    process.stdin.flush()
    return process


def end(process, expected=""):
    """`expected`: something that it has to complain about."""
    said = process.communicate(timeout=60)[1]
    is_right = process.returncode == 0 and (expected in said if expected else not said)
    if not is_right:
        print("     said:", process.returncode, said[-1500:])
    return is_right


def shot(process, name):
    """Takes a screenshot and waits for it, so that everything before it has happened."""
    process.stdin.write(f"shot {name}\n")
    process.stdin.flush()
    deadline = time.monotonic() + 20
    while not os.path.exists(f"{SHOTS}/{name}.png") and process.poll() is None and time.monotonic() < deadline:
        time.sleep(0.01)


def run(script, battery=72, expected="", **more):
    return end(start(script, battery, **more), expected)


def read_file(path):
    with open(path, "rb") as file:
        return file.read()


def read(path, mode="r"):
    try:
        with open(GAMES + path, mode) as file:
            return file.read()
    except OSError:
        return ""


def settings():
    return read("/saves/frontend.txt")


def unpacked(folder=""):
    if folder:
        return sorted(os.listdir(f"{CACHE}/{folder}")) if os.path.isdir(f"{CACHE}/{folder}") else []
    return sorted(os.path.relpath(path, CACHE) for path in glob.glob(CACHE + "/*/*"))


# ---- the checks ----
def names():
    text = "\n".join(["Legend of Zelda, The - Ocarina of Time (U) (V1.2) [!]", "Final Fantasy VII (USA) (Disc 2)"]) + "\n"
    result = subprocess.run([ROOT + "/frontend", "names"], input=text, capture_output=True, text=True)
    lines = [line.split("|")[:4] for line in result.stdout.splitlines()]
    check("reads names", lines == [["The Legend of Zelda - Ocarina of Time", "USA, version 1.2", "0", "0"],
                                   ["Final Fantasy VII", "USA", "0", "2"]], lines)


def looking_around():
    check("starts and stops", run("shot=01-home DOWN shot=02-home-down X shot=03-storage-empty B Y shot=04-settings "
                                  + "DOWN " * 15 + "shot=05-settings-end"))
    library = read("/roms/.library")
    is_right = library.startswith("library 1\n") and "Test Card (U) (V1.1) [!].gb" in library
    check("the library is remembered", is_right and "read me" not in library and "._" not in library, library[:400])
    check("there is a folder for each console", os.path.isdir(ROMS + "/lynx") and os.path.isdir(GAMES + "/bios"))
    run("SELECT shot=06-search DOWN DOWN DOWN DOWN shot=07-search-space UP UP UP UP UP UP RIGHT A shot=08-search-found "
        "RIGHT RIGHT RIGHT RIGHT shot=09-search-result")


# Consoles, two to a column: NES, Super Nintendo / Game Boy, PlayStation. Once a game has been unpacked, the row
# above them is where home starts.
def a_zip():
    run("DOWN A shot=10-snes RIGHT RIGHT DOWN shot=11-snes-down UP UP shot=12-letters RIGHT RIGHT RIGHT A "
        "shot=13-letter-chosen DOWN A shot=14-game A shot=15-unpacking settle shot=16-ready B shot=17-back")
    file = "/cache/snes/Beetle Run/1/Beetle Run (U) [!].sfc"
    check("a zip is unpacked", unpacked() == ["snes/Beetle Run"] and len(read(file, "rb")) == 500000, unpacked())
    check("an unpacked game says which version it is", read("/cache/snes/Beetle Run/.version") == "Beetle Run (U) [!]")


def versions():
    run("DOWN RIGHT A shot=20-gb A shot=21-gb-game A shot=22-versions UP shot=23-versions-up DOWN A shot=24-chosen "
        "settle DOWN A Y shot=25-all-versions RIGHT shot=26-translations wait=6000 shot=27-notes-moved A shot=28-replace")
    file = "/cache/gb/Test Card/1/Test Card (U) (V1.1) [!].gb"
    check("the best version comes out of a solid archive", read("/cache/gb/Test Card/.version") == "Test Card (U) (V1.1) [!]"
          and read(file, "rb")[:4] == b"GAME", unpacked())
    run("A DOWN A Y RIGHT A DOWN A settle shot=29-replaced")
    check("another version replaces it", read("/cache/gb/Test Card/.version") == "Test Card (J) [T+Spa]", settings())


def emulators():
    run("A DOWN DOWN A shot=30-emulators DOWN A shot=31-for-which-games A shot=32-emulator-chosen")
    check("the emulator can be set for one game", "emulator\tgb/Test Card\tmgba" in settings(), settings())


SAVES = "/saves/gb/Test Card"
CARD = "Test Card (J) [T+Spa]"


def states():
    folder = f"{GAMES}{SAVES}/states/{CARD}"
    return sorted(name for name in os.listdir(folder) if name.endswith(".state")) if os.path.isdir(folder) else []


# The test emulator shows a square that the direction pad moves.
def playing():
    run("A A shot=33-playing hold=RIGHT=500 wait=4000 shot=34-playing-clear MENU shot=35-paused DOWN A shot=36-saved B "
        "wait=4000 hold=DOWN=500 shot=37-moved MENU DOWN DOWN A shot=206-pick-a-save A wait=4000 shot=38-loaded MENU DOWN DOWN DOWN A settle shot=39-left")
    names = [f"0001-d1-{NOW}-mgba.state", f"0002-d1-{NOW}-mgba.auto.state"]
    check("a game is saved when asked and when it is left", states() == names, states())
    run("A A A wait=4000 shot=100-continued START MENU DOWN DOWN DOWN DOWN A")
    memory = read(f"{SAVES}/{CARD}.srm", "rb")
    check("the cartridge's memory is kept", memory == struct.pack("<II", 104, 64) and states() == names, memory)
    run("A UP A hold=LEFT=100 shot=101-from-start wait=9000 MENU DOWN DOWN DOWN A")
    names[1] = f"0003-d1-{NOW}-mgba.auto.state"
    check("leaving replaces only its own last save", states() == names, states())
    run("A A A wait=4000 shot=102-battery-low wait=9000 shot=103-battery-told", battery=4)


def saves_while_playing():
    """A few saves to pick from in the pause menu, one of which goes."""
    names = lambda: sorted(path.name[:4] for path in pathlib.Path(GAMES + "/saves/gb/Test Card/states/Test Card (U) (V1.1) [!]").glob("*.state"))
    shutil.rmtree(CACHE + "/gb", ignore_errors=True)
    run("DOWN RIGHT A A A settle")
    run("DOWN RIGHT A A A wait=4000 MENU DOWN A B hold=UP=300 MENU DOWN A DOWN shot=210-paused-with-saves A shot=211-pick-newest DOWN "
        "shot=212-pick-older X shot=213-delete-while-paused DOWN shot=214-delete-it A shot=215-deleted B B MENU")
    check("a save is deleted while playing", names() == ["0002"], names())


def a_speedrun():
    """A movie beside a game moves the square without anyone playing, and there are no saves of it."""
    game, content = ROMS + "/snes/Aardvark (U) [!]", b"GAME" + data(0.03)
    known = read_file(GAMES + "/saves/frontend.txt")
    # As if nothing was played yet, so that the buttons lead to the game.
    write(GAMES + "/saves/frontend.txt", b"setting\tzone\tAtlantic/Reykjavik\n")
    write(game + ".sfc", content)

    def movie(checksum):
        header = b"SMV\x1a" + struct.pack("<IIII", 1, 0, 0, 120) + bytes([1, 1, 1, 0x57]) + struct.pack("<II", 62, 64)
        write(game + ".smv", (header + bytes(3) + struct.pack("<I", checksum)).ljust(64, b"\0") + struct.pack("<H", 0x100) * 40 + bytes(160))

    movie(zlib.crc32(content))
    run("DOWN A RIGHT A shot=220-watch-a-speedrun DOWN A shot=221-watching hold=LEFT=3000 wait=4000 shot=222-watched-to-the-end MENU "
        "shot=223-watching-paused" + 12 * " wait=60000" + " B wait=5000 B wait=5000 POWER A")
    check("hibernating in a speedrun does not come back to a game", "\nresume\tplay" not in settings(), settings())
    run("settle shot=224-watched")
    check("a speedrun saves nothing", not os.path.exists(GAMES + "/saves/snes/Aardvark"))
    movie(1)
    run("A DOWN A settle shot=225-speedrun-for-another", expected="ended with")
    os.remove(game + ".smv")
    os.remove(game + ".sfc")
    write(GAMES + "/saves/frontend.txt", known)


def switching_off():
    process = start("A A A hold=UP=200")
    shot(process, "104-before")
    children = subprocess.run(["pgrep", "-P", str(process.pid)], capture_output=True, text=True).stdout.split()
    for game in children:
        os.kill(int(game), signal.SIGTERM)
    process.stdin.write("shot 105-switched-off\n")
    end(process)
    is_right = states()[-1:] == [f"0004-d1-{NOW}-mgba.auto.state"] and len(states()) == 2
    check("switching off saves the user's place", is_right, states())


def power_menu():
    """The program ends here when it would switch the handheld off, and the next start is the next time it is on."""
    run("DOWN POWER shot=110-power DOWN shot=111-power-shut-down B shot=112-power-closed")
    run("A POWER A shot=114-hibernating")
    run("shot=115-back-on-the-game")
    run("A A A hold=RIGHT=200 wait=4000 POWER shot=116-power-in-game B MENU POWER shot=117-power-over-pause B "
        "shot=118-still-paused B POWER A shot=120-game-hibernating")
    names = states()
    is_right = len(names) == 2 and names[-1].endswith(".auto.state") and "\nresume\t" in settings()
    check("hibernating saves the user's place", is_right, (names, settings()))
    run("wait=4000 shot=119-paused-after-hibernating A wait=4000 shot=121-goes-on-playing POWER DOWN A shot=122-game-shut-down")
    is_right = len(states()) == 2 and states()[-1] > names[-1] and "\nresume\t" not in settings()
    check("shutting down saves it too, but starts at the home screen", is_right, (states(), settings()))
    run("shot=123-home-again")


def left_alone():
    """The screen rests after two minutes, and the handheld goes to sleep after ten."""
    minute = " wait=60000"
    run("DOWN shot=130-touched wait=60000 wait=59000 shot=131-not-resting-yet wait=1000 shot=132-resting L1 "
        "POWER wait=1000 shot=142-still-resting DOWN shot=133-only-awake" + 10 * minute + " shot=134-after-sleep")
    run("wait=60000 wait=60000 shot=135-resting-battery-low", battery=15)
    run("A A A hold=RIGHT=200" + 3 * minute + " shot=136-played-is-not-alone MENU" + 2 * minute
        + " wait=100 shot=137-paused-rests R1 POWER shot=143-paused-still-rests DOWN shot=138-still-paused" + 10 * minute + " settle shot=139-paused-slept DOWN DOWN DOWN DOWN A")
    run("Y DOWN DOWN DOWN DOWN DOWN LEFT LEFT shot=140-never-rests" + 9 * minute + " shot=141-never-rested RIGHT RIGHT")
    check("when the screen rests can be set", "setting\trest-minutes\t2\n" in settings(), settings())


def a_queue():
    """While three discs are asked for at once, never more than one is being unpacked."""
    shutil.rmtree(CACHE + "/psx", ignore_errors=True)
    shutil.rmtree(CACHE + "/snes", ignore_errors=True)
    process = start("DOWN DOWN A A A B RIGHT A A B RIGHT A A shot=128-waiting X B B B X shot=129-queue settle")
    process.stdin.close()  # so that it ends by itself
    process.stdin = None
    most = 0
    while process.poll() is None:
        most = max(most, len(unpacked(".new")))
    end(process)
    wanted = [game for game in unpacked() if game.startswith("snes/")]
    check("games are unpacked one after the other", most == 1 and len(wanted) == 3, (most, unpacked()))


def resting_while_unpacking():
    """What the handheld was left alone for is told on the resting screen."""
    process = start("DOWN DOWN A DOWN DOWN RIGHT RIGHT RIGHT RIGHT A A B B B shot=207-unpacking-in-background wait=60000 wait=60000 settle "
                    "shot=208-resting-ready UP shot=209-ready-after-rest")
    end(process)
    shutil.rmtree(CACHE + "/snes", ignore_errors=True)


def power_menu_while_unpacking():
    shutil.rmtree(CACHE + "/psx", ignore_errors=True)
    # Large enough that it is still being unpacked when the power menu is used, also on a busy computer.
    name = "Long Journey (USA) (Disc 3)"
    os.remove(f"{ROMS}/psx/{name}.7z")
    seven(f"{ROMS}/psx/{name}.7z", {name + ".cue": f'GAME\nFILE "{name}.bin" BINARY\n'.encode(), name + ".bin": data(24)})
    run("DOWN RIGHT DOWN A A A POWER shot=124-power-unpacking DOWN A")
    was_there = unpacked("psx/Long Journey")
    run("settle shot=125-unpacked-after-start")
    check("unpacking goes on at the next start", not was_there and "3" in unpacked("psx/Long Journey"),
          (was_there, unpacked("psx/Long Journey"), settings()))


def other_discs():
    """Going on from a save on another disc, first with that disc unpacked and then without."""
    shutil.rmtree(CACHE + "/psx", ignore_errors=True)
    names = lambda: sorted(path.name for path in pathlib.Path(GAMES + "/saves/psx/Long Journey").rglob("*.state"))
    run("DOWN RIGHT DOWN A A DOWN A UP UP A A settle DOWN A DOWN A A settle A wait=4000 MENU DOWN A DOWN DOWN A")
    to_disc_1 = "A DOWN A UP A UP A wait=4000 MENU DOWN DOWN A "
    run(to_disc_1 + "DOWN shot=216-pick-another-disc A wait=4000 shot=217-on-another-disc MENU DOWN DOWN DOWN DOWN A")
    is_right = len(names()) == 2 and "\ndisc\tpsx/Long Journey\t2\n" in settings()
    check("a save on another unpacked disc starts the game again", is_right, (names(), settings()))
    shutil.rmtree(CACHE + "/psx/Long Journey/2")
    run(to_disc_1 + "shot=218-pick-a-disc-that-is-gone A shot=219-continue-with-it A settle wait=4000 shot=220-went-on")
    is_right = [name[:7] for name in names()] == ["0001-d2", "0002-d2", "0003-d1"] and unpacked("psx/Long Journey") == [".version", "1", "2"]
    check("a save on a disc that is not unpacked leads to unpacking it", is_right, (names(), unpacked("psx/Long Journey")))


def known_copies():
    """Without lists nothing is said, so only here there are some."""
    file = glob.glob(CACHE + "/gb/Test Card/1/*")[0]
    with open(file, "rb") as game:
        content = game.read()
    os.makedirs(TOP + "/lists")
    listed = f"{zlib.crc32(content):08X} {len(content)} Test Card"
    write(TOP + "/lists/gb.txt", f"00000000 1 Other\n{listed} (J) [!]\n".encode())
    run("A settle shot=126-verified-copy")
    check("a verified copy is known", re.search(r"\ncopy\tgb/Test Card\tverified ", settings()), settings())
    write(TOP + "/lists/gb.txt", f"{listed} (J) [b1]\n".encode())
    run("A settle shot=127-bad-copy")
    check("a damaged copy is known", re.search(r"\ncopy\tgb/Test Card\tbad ", settings()), settings())
    shutil.rmtree(TOP + "/lists")


def games_that_do_not_start():
    path = f"{GAMES}{SAVES}/states/{CARD}/{states()[-1]}"
    with open(path, "r+b") as file:
        file.truncate(20)
    check("a damaged save is told", run("A A A shot=106-damaged-save", expected="the save state"))
    os.remove(path)
    check("a crash comes back to the menus", run("A A A SELECT shot=107-crashed", expected="ended with signal"))
    check("a refused game is told", run("DOWN DOWN A UP A A shot=108-refused", expected="does not accept"))


def discs():
    run("DOWN RIGHT DOWN A A shot=40-psx-game A settle shot=41-disc-1 DOWN A shot=42-discs DOWN A shot=43-unpacking-2 "
        "settle shot=44-disc-2")
    is_right = unpacked("psx/Long Journey") == [".version", "1", "2"]
    file = "/cache/psx/Long Journey/2/Long Journey (USA) (Disc 2).bin"
    check("discs are unpacked one at a time and stay", is_right and len(read(file, "rb")) == 8000000, unpacked())
    run("A DOWN A DOWN DOWN X shot=45-nothing-to-remove UP X shot=46-remove-disc DOWN A settle")
    check("one disc can go", unpacked("psx/Long Journey") == [".version", "1"], unpacked("psx/Long Journey"))
    run("A DOWN A DOWN A settle")


def making_room():
    # 30 MB hold three discs and little else.
    run("DOWN DOWN A DOWN RIGHT RIGHT RIGHT RIGHT RIGHT A DOWN A A settle")
    run("RIGHT A DOWN A DOWN A shot=50-room DOWN DOWN A shot=51-choose DOWN A shot=52-remove-this B A DOWN A settle shot=53-disc-3")
    check("games go to make room", unpacked("psx/Long Journey") == [".version", "1", "2", "3"], unpacked())


def failures_to_unpack():
    run("DOWN DOWN A DOWN RIGHT RIGHT RIGHT A DOWN shot=60-letter-b RIGHT A A B settle shot=61-damaged-news START shot=62-damaged")
    is_clean = not any("Broken" in path for path in unpacked()) and not unpacked(".new")
    check("a damaged archive leaves nothing", is_clean, unpacked() + unpacked(".new"))
    run("DOWN DOWN A DOWN RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT A DOWN RIGHT A A settle shot=63-evil")
    found = glob.glob(TOP + "/**/evil.sfc", recursive=True)
    check("nothing is written outside the folder", found == [CACHE + "/snes/Evil/1/evil.sfc"], found)


def storage_and_settings():
    run("X shot=70-storage X shot=71-remove DOWN A shot=72-removed settle B shot=73-home")
    check("a removed game is gone", "snes/Evil" not in unpacked(), unpacked())
    run("Y shot=80-settings" + " DOWN" * 9 + " A shot=86-sizes UP shot=87-size-to-clear-for A shot=88-fit-into B DOWN DOWN A shot=81-more-space settle")
    with open(TOP + "/share") as file:
        check("the share of the card can be set", file.read().strip() == "4", os.listdir(TOP))
    run("DOWN DOWN A Y shot=82-languages X shot=83-all-languages B shot=84-all-games")
    check("all languages", "setting\tlanguages\t\n" in settings(), settings())


def box_art():
    make_downloads()
    run("DOWN DOWN A settle shot=85-box-art", RG_WGET=TOP + "/wget", expected="box art for snes/Dune Racer")
    with open(TOP + "/asked") as file:
        asked = [line.strip().rsplit("/", 1)[1] for line in file]
    lists = [name for name in asked if name.startswith("master:")]
    is_right = sorted(os.listdir(GAMES + "/covers/snes")) == [
        ".names", "Alpha Quest.jpg", "Beetle Run.jpg", "Comet.jpg", "Copper Mine.jpg", "Ember.jpg"]
    check("box art comes from the internet, damaged pictures do not", is_right, os.listdir(GAMES + "/covers/snes"))
    check("only what is missing is asked for", not any("Beetle" in name or "Europe" in name for name in asked), asked)
    os.remove(TOP + "/asked")
    run("Y DOWN DOWN A settle", RG_WGET=TOP + "/wget", expected="box art")
    check("the setting", "setting\tcovers\t0" in settings(), settings())


def wifi():
    saved = lambda: sorted(bytes.fromhex(name).decode() for name in os.listdir(TOP + "/wifi/saved"))
    eight = " A A A A A A A A "
    run("Y settle shot=150-wifi-not-connected A shot=151-wifi-looking settle shot=152-wifi-networks A shot=153-wifi-password"
        + eight + "L1 shot=154-wifi-capitals START shot=155-wifi-connecting settle shot=156-wifi-refused A "
        "shot=157-wifi-wrong-password A START settle shot=158-wifi-connected B shot=159-wifi-in-settings")
    with open(TOP + "/wifi/password") as file:
        password = file.read()
    check("a network is joined and kept", saved() == ["Maple House"] and password == "g" * 9 + "\n", (saved(), password))
    run("Y A settle UP DOWN DOWN DOWN DOWN DOWN A" + eight + "R1 shot=160-wifi-symbols START settle shot=161-wifi-failed A "
        "shot=162-wifi-could-not-connect B DOWN A shot=163-wifi-other-network A A START shot=164-wifi-perhaps-a-password START "
        "settle shot=165-wifi-hidden-network")
    check("a hidden network is joined and one that does not answer is not kept", saved() == ["Maple House", "gg"], saved())
    run("Y A settle Y shot=166-wifi-forget DOWN A settle shot=167-wifi-forgotten X settle shot=168-wifi-off B shot=169-wifi-off-in-settings")
    is_right = len(saved()) == 1 and os.path.exists(TOP + "/wifi/off")
    check("a network can be forgotten, and Wi-Fi turned off", is_right, saved())
    run("Y settle A X settle B B settle")
    with open(TOP + "/wifi/asked") as file:
        asked = file.read().split("\n")
    check("nothing is asked once nobody looks", asked[-2] == "done menus" and not os.path.exists(TOP + "/wifi/off"), asked[-9:])


def bluetooth():
    saved = lambda: sorted(os.listdir(TOP + "/bluetooth/saved"))
    run("Y settle DOWN shot=182-bluetooth-not-connected A shot=183-bluetooth-looking settle shot=184-bluetooth-found A shot=185-bluetooth-pairing "
        "settle shot=186-bluetooth-paired A shot=187-bluetooth-headphones B B shot=188-bluetooth-in-settings")
    check("a device is paired", saved() == [HEADPHONES], saved())
    # The second controller is player 2, until it is given to someone else.
    run("Y DOWN A settle DOWN A settle shot=189-bluetooth-find-new UP UP UP A settle DOWN DOWN DOWN A settle shot=190-bluetooth-two-controllers "
        "A shot=191-bluetooth-controller A shot=192-bluetooth-other-player B shot=193-bluetooth-several DOWN DOWN DOWN A settle "
        "shot=194-bluetooth-failed UP shot=205-bluetooth-failed-another DOWN A shot=195-bluetooth-could-not-pair B B settle", RG_SIGNAL="3", expected="no answer")
    check("players are remembered", settings().count("\nplayer\t") == 2 and len(saved()) == 3, (settings(), saved()))
    process = start("RIGHT RIGHT RIGHT RIGHT A A settle A wait=4000 settle MENU shot=196-paused-with-bluetooth B wait=9000", RG_SIGNAL="2")
    shot(process, "197-playing-with-bluetooth")
    subprocess.run([TOP + "/rg-bluetooth", "disconnect", PAD], check=True)
    process.stdin.write("settle\nshot 198-controller-lost\nkey A\nwait 100\nkey MENU\nshot 199-goes-on-without\n")
    end(process)
    run("Y DOWN A settle A A settle shot=200-bluetooth-disconnected Y shot=201-bluetooth-forget DOWN A settle shot=202-bluetooth-forgotten "
        "X settle shot=203-bluetooth-off B shot=204-bluetooth-off-in-settings")
    check("a device can be forgotten, and Bluetooth turned off", len(saved()) == 2 and os.path.exists(TOP + "/bluetooth/off"), saved())
    run("Y DOWN A X settle B B settle")
    with open(TOP + "/bluetooth/asked") as file:
        asked = file.read().split("\n")
    check("nobody looks for devices once nobody waits", asked[-3:-1] == ["on", "leave"], asked[-9:])


def clock_and_levels():
    """The volume and the brightness, the clock, and what the handheld is."""
    os.remove(TOP + "/clock")
    run("VOLUP wait=300 shot=170-volume wait=3000 shot=171-volume-gone Y DOWN DOWN DOWN DOWN LEFT shot=172-brightness DOWN DOWN DOWN A "
        "shot=173-clock-over-wifi DOWN A shot=174-time-zones DOWN DOWN DOWN A RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT RIGHT shot=181-time-zone-cities A shot=175-zone-chosen UP A DOWN DOWN DOWN DOWN LEFT "
        "shot=176-clock-by-hand B settle shot=177-clock-in-settings DOWN DOWN DOWN A settle shot=178-about B", RG_SIGNAL="3")
    with open(TOP + "/clock") as file:
        asked = file.read().split()
    check("the clock can be set by hand, and is kept", asked == ["auto", "hand", "keep"], asked)
    is_right = "setting\tzone\tEurope/Paris" in settings() and "setting\tclock-over-wifi\t0" in settings()
    check("the time zone is remembered", is_right, settings())
    run("A A A wait=4000 VOLDOWN wait=300 shot=179-volume-in-game wait=3000 shot=180-volume-gone-in-game", RG_SIGNAL="1")
    text = settings().replace("Europe/Paris", "Atlantic/Reykjavik").replace("clock-over-wifi\t0", "clock-over-wifi\t1")
    write(GAMES + "/saves/frontend.txt", text.encode())


def games_that_are_gone():
    shutil.rmtree(ROMS + "/snes")
    run("shot=90-without-snes")
    check("games that are gone disappear", "snes" not in read("/roms/.library"))
    shutil.rmtree(ROMS)
    check("an empty drive is fine", run("shot=91-empty"))


def a_new_card():
    drive = TOP + "/new-drive"
    write(TOP + "/faulty", b"")
    script = "shot=230-new-card POWER shot=231-power-without-drive B DOWN shot=232-new-card-fat A shot=233-setting-up settle shot=234-failed "
    run(script + "B UP A settle shot=235-no-games-ext4", expected="cannot set up the games drive", RG_GAMES=drive)
    asked = read_file(TOP + "/asked-drive").decode()
    check("a new drive is set up as the user wants, also after a failure", asked == "fat32\next4\n", asked)
    check("and then has a folder for each console", os.path.isdir(drive + "/roms/snes"))
    check("the next start does not ask again", run("Y B", RG_GAMES=drive) and read_file(TOP + "/asked-drive").decode() == asked)


def screens():
    command = [sys.executable, HERE + "/ci/compare-screens.py", SHOTS, HERE + "/approved-screens"]
    result = subprocess.run(command, capture_output=True, text=True)
    check("screens look as approved", result.returncode == 0, result.stderr)


def main():
    shutil.rmtree(TOP, ignore_errors=True)
    os.makedirs(SHOTS)
    random.seed(1)
    build()
    make_games()
    make_storage_tool()
    make_wifi_tool()
    make_bluetooth_tool()
    make_system_tools()
    make_drive_tool()
    # Its time is that of Greenwich all year.
    write(GAMES + "/saves/frontend.txt", b"setting\tzone\tAtlantic/Reykjavik\n")
    for part in (names, looking_around, a_zip, versions, emulators, playing, switching_off, power_menu, left_alone, known_copies, clock_and_levels,
                 games_that_do_not_start, discs, making_room, failures_to_unpack,
                 storage_and_settings, wifi, bluetooth, box_art, a_queue, resting_while_unpacking, power_menu_while_unpacking,
                 saves_while_playing, other_discs, a_speedrun, games_that_are_gone, a_new_card, screens):
        since = time.monotonic()
        part()
        if os.environ.get("TIMES"): print(f"     {part.__name__}: {time.monotonic() - since:.1f} s")
    print("screenshots are in", SHOTS)
    sys.exit(bool(failures))


main()

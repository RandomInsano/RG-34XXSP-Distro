#!/usr/bin/env python3
"""Make the lists of known game copies that the handheld checks games against (see rg-good).
    tools/good-lists.py      downloads GoodTools' lists (59 MB) and rewrites rootfs/overlay/usr/share/good-games/
The result is in git, so this is needed only to change it. The same input always gives the same files.

One text file for each console, CONSOLE.txt, sorted, a line for each known copy:
    CRC32 SIZE NAME      8 capital hex digits, bytes, and GoodTools' name, whose tags say how good the copy is
Left out of the originals: MD5 and SHA-1, which would make them five times as big. CRC32 and size together tell the copies
apart, but anyone could forge a match: this finds damaged and altered games, not malicious ones."""
import hashlib, html, io, os, re, tarfile, urllib.request

COMMIT = '5cbd95ef3f5904b9e067042ae8dd08a35c39c89a'
SHA256 = '279891b8ab44a6cac767bb222b882946ce5118f9325ca468ba6f89170ce1ec18'
URL = f'https://github.com/SnowflakePowered/opengood/archive/{COMMIT}.tar.gz'
# The menus' names for the consoles (ids in consoles.rs). GoodTools has nothing for PlayStation and Sega CD.
LISTS = {'nes': 'NES', 'snes': 'SNES', 'gen': 'Gen.Gen', 'gb': 'GBx.GB', 'gba': 'GBA.GBA', 'n64': 'N64', 'gg': 'GG', 'gbc': 'GBx.GBC',
	'sms': 'SMS', '32x': 'Gen.32X', 'tg16': 'PCE', 'a26': '2600', 'lynx': 'Lynx', 'ngpc': 'NGPx', 'ws': 'WSx', 'vb': 'VBoy'}
ABOUT = f"""Known copies of games, by checksum: "CRC32 SIZE NAME" lines, one file for each console. Checked by rg-good.
From the GoodTools lists of April 2016, as published by OpenGood, which gave up its rights to them (CC0 1.0):
https://github.com/SnowflakePowered/opengood ({COMMIT[:12]})
Made by tools/good-lists.py. These are names and checksums only, no games.
"""

def main():
	folder = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../rootfs/overlay/usr/share/good-games')
	with urllib.request.urlopen(URL) as reply: packed = reply.read()
	if hashlib.sha256(packed).hexdigest() != SHA256: raise SystemExit('good-lists: the download is not the expected file')
	os.makedirs(folder, exist_ok=True)
	with tarfile.open(fileobj=io.BytesIO(packed)) as archive:
		for console, name in LISTS.items():
			text = archive.extractfile(f'opengood-{COMMIT}/dats/Open{name}.dat').read().decode()
			roms = re.findall(r'<rom name="([^"]+)" size="(\d+)" crc="([0-9A-Fa-f]{8})"', text)
			if len(roms) != text.count('<rom '): raise SystemExit(f'good-lists: cannot read all of {name}')
			lines = sorted(f'{crc.upper()} {size} {html.unescape(rom)}\n' for rom, size, crc in roms)
			with open(os.path.join(folder, console + '.txt'), 'w', newline='\n') as out: out.writelines(lines)
			print(f'{console:5}{len(lines):7} copies')
	with open(os.path.join(folder, 'ABOUT'), 'w') as out: out.write(ABOUT)

if __name__ == '__main__': main()

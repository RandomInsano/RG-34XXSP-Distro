#!/usr/bin/env python3
"""Make a stand-in for a whole games library: real archives with the real names and sizes, and only zeros inside.
    tools/dummy-games.py FOLDER [CONSOLE...]     all if none is named; those that are there already are left alone
Consoles: nes snes gen gb gba n64 gg gbc sms 32x tg16 a26 lynx ngpc ws vb psx
For trying out the game list, the search, unpacking and the cache. Nothing in it can be played.

Cartridges      GoodTools names (April 2016, from OpenGood), as GoodMerge packs them: one solid 7z for each title, with all
                its versions and the hacks made of it. Super Mario World has thousands
PlayStation     Redump names, as GoodTools has no PlayStation set: one 7z for each disc, with a .cue that is real text. The
                list gives only the first track of discs with music, so those get one more track of a made-up size
Writes FOLDER/roms/CONSOLE/. Lists of names are downloaded once, into FOLDER/lists/. A console with too many files for one
FAT32 folder is split by first letter. Zeros unpack faster than games do: don't measure speed with these."""
import binascii, collections, html, lzma, multiprocessing, os, re, shutil, struct, sys, urllib.request
from functools import lru_cache

GOOD = 'https://raw.githubusercontent.com/SnowflakePowered/opengood/master/dats/Open%s.dat'
# The menus' names for the consoles (ids in consoles.rs). Sega CD is missing: GoodTools has no set for it.
LISTS = {console: GOOD % name for console, name in {'nes': 'NES', 'snes': 'SNES', 'gen': 'Gen.Gen', 'gb': 'GBx.GB', 'gba': 'GBA.GBA',
	'n64': 'N64', 'gg': 'GG', 'gbc': 'GBx.GBC', 'sms': 'SMS', '32x': 'Gen.32X', 'tg16': 'PCE', 'a26': '2600', 'lynx': 'Lynx',
	'ngpc': 'NGPx', 'ws': 'WSx', 'vb': 'VBoy'}.items()}
LISTS['psx'] = 'https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/redump/Sony%20-%20PlayStation.dat'
PIECE = 64 << 20	# zeros are packed once in this size and in halves of it, and the results are repeated
SECTOR, CD = 2352, 734_000_000
DATE = 946_684_800	# 2000-01-01, so that every run gives the same files

# ---- zeros: their checksum and packed form, without going through them ----
def times(a, b):	# polynomials modulo CRC-32's, lowest power in the highest bit
	product = 0
	while a:
		if a & 1 << 31: product ^= b
		a = a << 1 & 0xffffffff
		b = b >> 1 ^ (0xedb88320 if b & 1 else 0)
	return product

@lru_cache(None)
def crc_of_zeros(size):
	power, step, bits = 1 << 31, 1 << 30, size * 8
	while bits:
		if bits & 1: power = times(power, step)
		step, bits = times(step, step), bits >> 1
	return times(power, 0xffffffff) ^ 0xffffffff

def lzma2(data):	# without the end mark, so that more can follow. Starts afresh, whatever came before
	return lzma.compress(data, lzma.FORMAT_RAW, filters=[{'id': lzma.FILTER_LZMA2, 'preset': 1}])[:-1]

@lru_cache(None)
def packed_piece(size): return lzma2(bytes(size))

def pack(content):	# a number of zeros, or bytes
	if isinstance(content, bytes): return lzma2(content)
	packed, piece = packed_piece(PIECE) * (content // PIECE), PIECE
	content %= PIECE
	while content:	# smaller and smaller pieces, most of them seen before
		piece = piece // 2 if piece > 1 << 20 else content
		if content >= piece: packed, content = packed + packed_piece(piece), content - piece
	return packed

# ---- 7z ----
def number(value):
	for extra in range(8):
		if value < 1 << 7 * (extra + 1):
			first = (0xff00 >> extra & 0xff) | value >> 8 * extra
			return bytes([first]) + (value & (1 << 8 * extra) - 1).to_bytes(extra, 'little')
	return b'\xff' + value.to_bytes(8, 'little')

def seven_zip(files):	# [(name, content)] in one solid block
	sizes = [len(c) if isinstance(c, bytes) else c for _, c in files]
	sums = [binascii.crc32(c) if isinstance(c, bytes) else crc_of_zeros(c) for _, c in files]
	data = b''.join(pack(c) for _, c in files) + b'\0'
	count, total = len(files), sum(sizes)
	memory = next(p for p in range(41) if (2 | p & 1) << p // 2 + 11 >= min(total, 64 << 20))
	names = b'\0' + ''.join(name + '\0' for name, _ in files).encode('utf-16-le')
	date = struct.pack('<Q', (DATE + 11_644_473_600) * 10_000_000)
	about = lambda kind, body: bytes([kind]) + number(len(body)) + body
	header = (b'\1\4'
		+ b'\6' + number(0) + number(1) + b'\x09' + number(len(data)) + b'\0'
		+ b'\7\x0b' + number(1) + b'\0' + number(1) + b'\x21\x21' + number(1) + bytes([memory]) + b'\x0c' + number(total) + b'\0'
		+ b'\x08' + (b'\x0d' + number(count) + b'\x09' + b''.join(map(number, sizes[:-1])) if count > 1 else b'')
		+ b'\x0a\1' + b''.join(struct.pack('<I', s) for s in sums) + b'\0\0'
		+ b'\5' + number(count) + about(0x11, names) + about(0x14, b'\1\0' + date * count)
		+ about(0x15, b'\1\0' + struct.pack('<I', 0x20) * count) + b'\0\0')
	start = struct.pack('<QQI', len(data), len(header), binascii.crc32(header))
	return b"7z\xbc\xaf'\x1c\0\4" + struct.pack('<I', binascii.crc32(start)) + start + data + header

# ---- which games there are ----
# What GoodTools means by "(SMW1 Hack)", where that is not how the game's own name starts
ORIGINALS = {
	'nes': {'SMB1': 'Super Mario Bros.', 'SMB2': 'Super Mario Bros. 2', 'SMB3': 'Super Mario Bros. 3', 'VS SMB1': 'VS. Super Mario Bros.',
		'SMB1+Duck Hunt': 'Super Mario Bros. + Duck Hunt', 'FF1': 'Final Fantasy', 'CV': 'Castlevania', 'Zelda': 'Legend of Zelda, The',
		'CV2': "Castlevania II - Simon's Quest", 'Captain Tsubasa II': 'Captain Tsubasa Vol. II - Super Striker', 'Lolo1': 'Adventures of Lolo',
		'Lolo2': 'Adventures of Lolo 2', 'Haou no Tairiku': 'Sangokushi II - Haou no Tairiku', 'DQ3': 'Dragon Quest III - Soshite Densetsu e...',
		'TMNT1': 'Teenage Mutant Ninja Turtles', 'TMNT2': 'Teenage Mutant Ninja Turtles II - The Arcade Game', 'Macross': 'Choujikuu Yousai - Macross',
		'Legend of Kage': 'Legend of Kage, The', 'Goonies': 'Goonies, The', 'Earthbound Zero': 'Earthbound'},
	'snes': {'SMW1': 'Super Mario World', 'SWM1': 'Super Mario World', 'SMW': 'Super Mario World', 'SMW2': "Super Mario World 2 - Yoshi's Island",
		'TSB': 'Tecmo Super Bowl', 'TSB3': 'Tecmo Super Bowl III - Final Edition', 'FF2': 'Final Fantasy II', 'FF3': 'Final Fantasy III',
		'FF4': 'Final Fantasy IV', 'FF6': 'Final Fantasy VI', 'SMRPG': 'Super Mario RPG - Legend of the Seven Stars', 'SMK': 'Super Mario Kart',
		'SMA': 'Super Mario All-Stars', 'SMB3': 'Super Mario All-Stars', 'Zelda': 'Legend of Zelda, The - A Link to the Past',
		'Zelda 3': 'Legend of Zelda, The - A Link to the Past', 'DKC1': 'Donkey Kong Country', 'DKC2': "Donkey Kong Country 2 - Diddy's Kong Quest",
		'Ken Griffy': 'Ken Griffey Jr. Presents Major League Baseball', 'SSF II - The New Challengers': 'Super Street Fighter II - The New Challengers',
		'FE4': 'Fire Emblem - Seisen no Keifu', 'Fire Emblem 4': 'Fire Emblem - Seisen no Keifu', 'Fire Emblem': 'Fire Emblem - Monshou no Nazo', 'Dezaemon BS-X': 'Kaite Tsukutte Asoberu Dezaemon',
		"Nigel Mansell's Racing": "Nigel Mansell's World Championship Racing", 'Street Fighter II': 'Street Fighter II - The World Warrior'},
	'gen': {'S1': 'Sonic The Hedgehog', 'S2': 'Sonic The Hedgehog 2', 'S3': 'Sonic The Hedgehog 3', 'Sonic 3': 'Sonic The Hedgehog 3', 'SK': 'Sonic and Knuckles',
		'SC': 'Sonic Compilation', 'Aladdin': "Disney's Aladdin", 'Sonic 2': 'Sonic The Hedgehog 2', 'Sonic 3D': 'Sonic 3D Blast',
		'Ultimate Mortal Kombat Trilogy': 'Ultimate Mortal Kombat 3'},
	'gb': {'Red': 'Pokemon - Red Version', 'Pokemon Red': 'Pokemon - Red Version', 'Blue': 'Pokemon - Blue Version',
		'Pokemon Blue': 'Pokemon - Blue Version', 'SML': 'Super Mario Land', 'Zelda': "Legend of Zelda, The - Link's Awakening",
		'Final Fantasy': 'Final Fantasy Legend, The', 'Final Fantasy Adv': 'Final Fantasy Adventure'},
	'gbc': {'Gold': 'Pokemon - Gold Version', 'Pokemon Gold': 'Pokemon - Gold Version', 'Silver': 'Pokemon - Silver Version',
		'Pokemon Silver': 'Pokemon - Silver Version', 'Yellow': 'Pokemon - Yellow Version', 'Pokemon Yellow': 'Pokemon - Yellow Version',
		'Crystal': 'Pokemon - Crystal Version', 'Kin': 'Pocket Monsters Kin', 'Pokemon Crystal': 'Pokemon - Crystal Version',
		'Gelbe': 'Pokemon - Gelbe Edition', 'Pokemon Gelbe': 'Pokemon - Gelbe Edition',
		'Zelda DX': "Legend of Zelda, The - Link's Awakening DX"},
	'gba': {'Red': 'Pokemon Red', 'Fire Red': 'Pokemon - Fire Red', 'Leaf Green': 'Pokemon - Leaf Green', 'Ruby': 'Pokemon - Ruby', 'Sapphire': 'Pokemon - Sapphire',
		'Emerald': 'Pokemon - Emerald', 'FE7': 'Fire Emblem', 'FE8': 'Fire Emblem - The Sacred Stones',
		'Pokemon Emerald': 'Pokemon - Emerald', 'Pokemon Expert Emerald': 'Pokemon - Emerald', 'Pokemon Fire Red': 'Pokemon - Fire Red'},
	'n64': {'SM64': 'Super Mario 64', 'GE': 'GoldenEye 007', 'OoT': 'Legend of Zelda, The - Ocarina of Time', 'PD': 'Perfect Dark',
		'OoT Debug': 'Legend of Zelda, The - Ocarina of Time', 'BK': 'Banjo-Kazooie', 'SSB': 'Super Smash Bros.', 'FZX': 'F-ZERO X', 'F-ZERO': 'F-ZERO X',
		'MM': "Legend of Zelda, The - Majora's Mask", 'SC': 'StarCraft 64', 'PM': 'Paper Mario', 'Mortal Kombat': 'Mortal Kombat Trilogy'},
	'sms': {'PS': 'Phantasy Star', 'Wonder Boy in MW': 'Wonder Boy in Monster World', 'Wonder Boy in ML': 'Wonder Boy in Monster Land',
		'Sonic 1': 'Sonic The Hedgehog', 'Sonic 2': 'Sonic The Hedgehog 2'},
	'a26': {'Bezerk': 'Berzerk', 'Berzek': 'Berzerk', 'E.T.': 'E.T. The Extra-Terrestrial',
		'Star Trek - SOS': 'Star Trek - Strategic Operations Simulator', 'Pigs in Space': 'Pigs in Space starring Miss Piggy', 'Pro Wrestling': 'Title Match Pro Wrestling'},
}
# Games in emulators for the Game Boy Advance are named after those
INSIDE = {'PocketNES V9.98 - ': ['nes'], 'Goomba V2.2 - ': ['gb', 'gbc']}

def letters(text): return re.sub(r'[^a-z0-9]+', '', text.lower().replace('&', 'and'))
def title_of(name): return re.split(r' ?[(\[]', name)[0] or name

class Originals:	# of a console: finds the game that a hack was made of
	def __init__(self, console, counts):	# how many versions each title has; if it could be several, the most wins
		self.console, self.titles, self.starts, self.parts = console, {}, {}, {}
		for title, _ in counts.most_common():
			self.titles.setdefault(letters(title), title)
			before = self.inside(title)
			words = title[len(before):].split(' ')
			for end in range(1, len(words) + 1):	# "Zelda II" for "Zelda II - The Adventure of Link"
				if end < len(words) and words[end] != '-': continue
				start = re.sub(r', (The|A)$', '', ' '.join(words[:end])).split(' ')
				self.starts.setdefault(letters(before + ' '.join(start)), title)
				for first in range(1, len(start)):	# "Bayou Billy" for "Adventures of Bayou Billy, The"
					self.parts.setdefault(letters(before + ' '.join(start[first:])), title)

	def inside(self, title): return next((start for start in INSIDE if title.startswith(start)), '')

	def find(self, before, game):
		for table in [*INSIDE.get(before, []), self.console]:
			full = ORIGINALS.get(table, {}).get(game)
			if full and letters(before + full) in self.titles: return self.titles[letters(before + full)]
		key = letters(before + game)
		return (self.titles.get(key) or self.starts.get(key)) if len(letters(game)) > 2 else None

	def of(self, name):	# None if there is no telling
		if 'Hack)' not in name: return None
		title, tag = title_of(name), re.search(r'\(([^()]+) Hack\)', name)
		before = self.inside(title)
		if tag:	# "(SMB3 PRG0 Hack)"
			game = re.sub(r' (PRG\d|REV ?\d+|V?\d\.\d\w*|PAL)$', '', tag[1])
			found = self.find(before, tag[1]) or self.find(before, game) or self.titles.get(letters(title))
			if not found and len(game) > 4: found = self.parts.get(letters(before + game))
			if found: return found
		words = title[len(before):].split(' ')	# "Metroid - Bigger Rooms (Hack)": the longest start that is a game
		for count in range(len(words), 0, -1):
			start = re.sub(r', (The|A)$', '', ' '.join(words[:count]))
			# "Pokemon" alone is no game, just the start of many
			if words[count - 1] != '-' and (count > 1 or letters(before + start) in self.titles or start in ORIGINALS.get(self.console, {})):
				found = self.find(before, start)
				if found: return found
		return None

def cartridges(text, console):
	roms = [(html.unescape(name), int(size)) for name, size in re.findall(r'<rom name="([^"]+)" size="(\d+)"', text)]
	originals = Originals(console, collections.Counter(title_of(os.path.splitext(name)[0]) for name, _ in roms if 'Hack)' not in name))
	titles, spelled = collections.defaultdict(list), {}
	for name, size in roms:
		stem = os.path.splitext(name)[0]
		title = originals.of(stem) or title_of(stem)
		titles[title.lower()].append((name, size))	# FAT32 can't keep two names apart by their capitals
		spelled.setdefault(title.lower(), title)
	return [(spelled[title], files) for title, files in titles.items()]

def discs(text):
	for name, size in dict(re.findall(r'rom \( name "([^"]+)\.bin" size (\d+)', text)).items():
		size, disc = int(size), re.sub(r' \(Track \d+\)$', '', name)
		tracks = [(name + '.bin', size, 'MODE2/2352', 0)]
		if disc != name:
			room = max(CD - size, 2000 * SECTOR)
			music = max(room * (binascii.crc32(name.encode()) & 0xffff) >> 16, 1000 * SECTOR) // SECTOR * SECTOR
			tracks.append((re.sub(r'\d(?=\)$)', '2', name) + '.bin', music, 'AUDIO', 2))
		cue = ''.join('FILE "%s" BINARY\r\n  TRACK %02d %s\r\n%s    INDEX 01 00:%02d:00\r\n'
			% (file, i, mode, '    INDEX 00 00:00:00\r\n' if gap else '', gap) for i, (file, _, mode, gap) in enumerate(tracks, 1))
		yield disc, [(disc + '.cue', cue.encode())] + [(file, bytes_) for file, bytes_, _, _ in tracks]

def write(job):
	path, files = job
	data = seven_zip(files)
	with open(path, 'wb') as file: file.write(data)
	os.utime(path, (DATE, DATE))
	return len(data)

def main():
	wanted = sys.argv[2:] or list(LISTS)
	if len(sys.argv) < 2 or sys.argv[1].startswith('-') or set(wanted) - set(LISTS): sys.exit(__doc__)
	folder = sys.argv[1]
	os.makedirs(folder + '/lists', exist_ok=True)
	for console in wanted:
		there = folder + '/roms/' + console
		if os.path.exists(there):
			print(f'{console}: is there already. To make it again, remove {there}')
			continue
		names = f'{folder}/lists/{console}.dat'
		if not os.path.exists(names):
			with urllib.request.urlopen(LISTS[console], timeout=60) as answer: text = answer.read()
			with open(names, 'wb') as file: file.write(text)
		with open(names, encoding='utf-8') as file: text = file.read()
		games = list(discs(text) if console == 'psx' else cartridges(text, console))
		assert len({title.lower() for title, _ in games}) == len(games), 'two archives with the same name'
		# FAT32 takes 65536 entries in a folder; a long name needs one for every 13 letters, and one more
		is_split = sum(2 + (len(title) + 3) // 13 for title, _ in games) > 60_000
		jobs, new = [], there + '.unfinished'	# the menus don't look in there
		shutil.rmtree(new, ignore_errors=True)
		for title, files in games:
			letter = title[0].upper() if title[0].isascii() and title[0].isalpha() else '0-9'
			place = f'{new}/{letter}' if is_split else new
			os.makedirs(place, exist_ok=True)
			jobs.append((f'{place}/{title}.7z', files))
		with multiprocessing.Pool() as pool: packed = pool.map(write, jobs, chunksize=16)
		os.rename(new, there)
		inside = [len(c) if isinstance(c, bytes) else c for _, files in games for _, c in files]
		print(f'{console}: {len(games)} archives with {len(inside)} files, {sum(packed) / 1e6:.0f} MB; '
			f'unpacked {sum(inside) / 1e9:.1f} GB{", in folders by letter" if is_split else ""}', flush=True)

if __name__ == '__main__': main()

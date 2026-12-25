#!/usr/bin/env python3
"""Check rg-good and the lists of known games. Needs a C compiler; downloads nothing and takes a few seconds.
    tests/test-rg-good.py"""
import binascii, os, random, re, subprocess, sys, tempfile

TOP = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
LISTS = os.path.join(TOP, 'rootfs/overlay/usr/share/good-games')
failed = 0

def check(what, ok):
	global failed
	failed += not ok
	print('ok  ' if ok else 'FAIL', what)

def main():
	with tempfile.TemporaryDirectory() as folder:
		program = os.path.join(folder, 'rg-good')
		subprocess.run(['cc', '-O1', '-g', '-Wall', '-Wextra', '-Werror', '-fsanitize=address,undefined', '-o', program,
			os.path.join(TOP, 'tools/rg-good/rg-good.c')], check=True)
		lists, roms = os.path.join(folder, 'lists'), os.path.join(folder, 'roms')
		os.makedirs(lists)
		game = random.Random(1).randbytes
		known = {}
		def add(console, name, data): known.setdefault(console, []).append(f'{binascii.crc32(data):08X} {len(data)} {name}\n')
		def run(path, data, *options, pipe=False):
			full = os.path.join(roms, path)
			os.makedirs(os.path.dirname(full), exist_ok=True)
			with open(full, 'wb') as out: out.write(data)
			done = subprocess.run([program, '-l', lists, *options, '-' if pipe else full], input=data if pipe else None, capture_output=True)
			return done.returncode, (done.stdout + done.stderr).decode()

		n64, nes, snes = b'\x80\x37\x12\x40' + game(4096 - 4), game(40960), game(65536)
		lynx, card = game(131072), game(8192)
		add('n64', 'Game (U) [!].z64', n64); add('nes', 'Game (U) [!].nes', nes); add('snes', 'Game (U) [!].smc', snes)
		add('lynx', 'Game (U).lnx', lynx); add('tg16', 'Game (J).pce', b'\0' * 512 + card)
		tags = {'[!]': 'GOOD', '': 'KNOWN', '[a1]': 'KNOWN', '[o2]': 'KNOWN', '[C][!]': 'GOOD', '[b1]': 'DAMAGED', '[x]': 'DAMAGED',
			'[b3][o1]': 'DAMAGED', '[h1]': 'ALTERED', '[hIR]': 'ALTERED', '[f1]': 'ALTERED', '[t2]': 'ALTERED', '[p1]': 'ALTERED',
			'[T+Fre1.0_Someone]': 'ALTERED', '[T-Ger]': 'ALTERED', '(Hack)': 'ALTERED', '[Bonus]': 'KNOWN'}
		copies = {tag: game(2048) for tag in tags}
		for tag, data in copies.items(): add('gb', f'Game (U) {tag}.gb', data)
		for console, lines in known.items():
			with open(os.path.join(lists, console + '.txt'), 'w') as out: out.writelines(sorted(lines))

		for tag, word in tags.items():
			code, text = run('gb/g.gb', copies[tag])
			check(f'a copy tagged "{tag}" is {word}', word in text and code == (word not in ('GOOD', 'KNOWN')))
		swapped = bytes(n64[i ^ 1] for i in range(len(n64)))
		little = bytes(n64[i ^ 3] for i in range(len(n64)))
		for what, path, data in (
			('N64, native order', 'n64/a.z64', n64), ('N64, swapped pairs', 'n64/a.v64', swapped), ('N64, groups of four', 'n64/a.n64', little),
			('NES without a header', 'nes/a.nes', nes), ('NES with a header', 'nes/a.nes', b'NES\x1a' + bytes(12) + nes),
			('SNES without a header', 'snes/a.sfc', snes), ('SNES with a copier header', 'snes/a.smc', bytes(512) + snes),
			('Lynx with a header', 'lynx/a.lnx', b'LYNX' + bytes(60) + lynx), ('a list entry with its header', 'tg16/a.pce', bytes(512) + card),
			('a folder inside the console\'s', 'snes/S/a.sfc', snes)):
			code, text = run(path, data)
			check(what, code == 0 and ('GOOD' in text or 'KNOWN' in text))
		for what, data in (('one bit wrong', snes[:-1] + bytes([snes[-1] ^ 1])), ('cut short', snes[:-1024]), ('a byte too long', snes + b'\0'),
			('empty', b'')):
			code, text = run('snes/bad.sfc', data)
			check(f'{what}: UNKNOWN', code == 1 and 'UNKNOWN' in text)
		check('from a pipe', run('x/a', snes, '-c', 'snes', pipe=True)[0] == 0)
		check('the wrong console: UNKNOWN', run('x/a', snes, '-c', 'gb')[0] == 1)
		check('no list for the folder', run('x/a', snes)[0] == 2)
		check('a console that is no name', run('x/a', snes, '-c', '../lists/snes')[0] == 2)
		check('an archive is refused', all(run('snes/a', start + bytes(64))[0] == 2 for start in (b'PK\3\4', b'7z\xbc\xaf\x27\x1c', b'Rar!')))
		check('too large a file is refused', run('snes/a', bytes((128 << 20) + 1))[0] == 2)
		missing = subprocess.run([program, '-l', lists, '-c', 'snes', os.path.join(roms, 'none')], capture_output=True)
		check('a missing file', missing.returncode == 2)

	files = sorted(f for f in os.listdir(LISTS) if f.endswith('.txt'))
	line = re.compile(r'[0-9A-F]{8} [1-9][0-9]* [^\n]+\n')
	for file in files:
		with open(os.path.join(LISTS, file), encoding='utf-8', newline='') as text: lines = text.readlines()
		check(f'{file}: {len(lines)} lines, sorted and well formed', lines == sorted(lines) and all(map(line.fullmatch, lines))
			and max(len(l.encode()) for l in lines) < 1024)
	check('16 consoles', len(files) == 16)
	print(f'{failed} failed'); sys.exit(failed > 0)

if __name__ == '__main__': main()

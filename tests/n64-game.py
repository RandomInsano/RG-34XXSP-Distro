#!/usr/bin/env python3
"""Make a small Nintendo 64 game to test the emulator with, as there is no free one.
    tests/n64-game.py FILE.z64
A textured square on a blue background, which the control pad moves two dots at a time. It starts where the cartridge says,
and START writes its place there: x and y, four bytes each. The stick moves a yellow mark, and each button that is down lights
one of 16 cells along the top, in the order of the controller's data: A B Z START, up down left right, two unused, L R, C up,
C down, C left, C right. The bar at the bottom grows by one dot with every picture. There is a steady tone.
All of it is in the 4 KB that the console loads by itself, in the CPU's own words: there is no assembler for it here."""
import struct, sys

NAMES = 'zero at v0 v1 a0 a1 a2 a3 t0 t1 t2 t3 t4 t5 t6 t7 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp fp ra'.split()
R = {name: place for place, name in enumerate(NAMES)}
words, labels, jumps = [], {}, []
def immediate(code, target, source, value): words.append(code << 26 | R[source] << 21 | R[target] << 16 | value & 0xffff)
def register(code, result, left, right, shift=0): words.append(R[left] << 21 | R[right] << 16 | R[result] << 11 | shift << 6 | code)
def addiu(t, s, v): immediate(9, t, s, v)
def andi(t, s, v): immediate(12, t, s, v)
def ori(t, s, v): immediate(13, t, s, v)
def lui(t, v): immediate(15, t, 'zero', v)
def lw(t, v, s): immediate(35, t, s, v)
def sw(t, v, s): immediate(43, t, s, v)
def addu(d, s, t): register(33, d, s, t)
def or_(d, s, t): register(37, d, s, t)
def sll(d, t, n): register(0, d, 'zero', t, n)
def srl(d, t, n): register(2, d, 'zero', t, n)
def sra(d, t, n): register(3, d, 'zero', t, n)
def srlv(d, t, s): register(6, d, s, t)
def li(t, v): lui(t, v >> 16 & 0xffff); ori(t, t, v)
def label(name): labels[name] = len(words)
def branch(code, s, t, name):	# with nothing in the delay slot
	jumps.append((len(words), name)); immediate(code, t, s, 0); words.append(0)
def beq(s, t, name): branch(4, s, t, name)
def bne(s, t, name): branch(5, s, t, name)

PICTURES, LIST, PAD, SOUND, TEXTURE = 0x100000, 0x180000, 0x190000, 0x1a0000, 0x1b0000
RATE, SAMPLES = 32000, 536
def draw(high, low=None, more=None):	# adds a command to the list at s1. `more`: a register that is added to the first half
	li('t0', high)
	if more: or_('t0', 't0', more)
	sw('t0', 0, 's1')
	if low is not None: li('t1', low)
	sw('t1', 4, 's1'); addiu('s1', 's1', 8)
def colour(value): draw(0xe7000000, 0); draw(0xf7000000, value << 16 | value)
def box(x, y, width, height):	# x and y are registers
	addiu('t2', x, width - 1); sll('t2', 't2', 14); addiu('t3', y, height - 1); sll('t3', 't3', 2); or_('t2', 't2', 't3')
	sll('t1', x, 14); sll('t3', y, 2); or_('t1', 't1', 't3')
	draw(0xf6000000, None, 't2')
def ask_pif(name):	# sends the 64 bytes at PAD to the controllers and the cartridge, and gets the answers
	for port in (0x10, 4):
		li('t0', PAD); sw('t0', 0, 's5'); li('t0', 0x1fc007c0); sw('t0', port, 's5')
		label(f'{name}{port}'); lw('t0', 24, 's5'); andi('t0', 't0', 3); bne('t0', 'zero', f'{name}{port}')
def message(*eight):
	for place, word in enumerate(eight): li('t0', word); sw('t0', place * 4, 's6')
	for place in range(len(eight), 16): sw('zero' if place < 15 else 'k0', place * 4, 's6')

# s0 picture that is drawn, s1 end of the list, s2 s3 the square's place, s4 pictures so far, s5 SI, s6 PAD, s7 VI, k0 = 1
li('s5', 0xa4800000); li('s6', 0xa0000000 | PAD); li('s7', 0xa4400000); addiu('k0', 'zero', 1); addiu('s4', 'zero', 0)
for place, value in enumerate([0x3202, PICTURES, 320, 2, 0, 0x03e52239, 0x20d, 0xc15, 0x0c150c15, 0x006c02ec, 0x002501ff,
                               0x000e0204, 0x200, 0x400]):
	li('t0', value); sw('t0', place * 4, 's7')
li('t0', 0xa0000000 | TEXTURE); addiu('t1', 'zero', 512); li('t2', 0xffff07c1); addiu('t4', 'zero', 0)	# stripes
label('texture'); sw('t2', 0, 't0'); addiu('t0', 't0', 4); addiu('t1', 't1', -1); bne('t1', 'zero', 'texture')
li('t0', 0xa0000000 | SOUND); addiu('t1', 'zero', SAMPLES)	# a square wave
label('sound'); andi('t2', 't1', 32); li('t3', 0x04000400); bne('t2', 'zero', 'high'); li('t3', 0xfc00fc00)
label('high'); sw('t3', 0, 't0'); addiu('t0', 't0', 4); addiu('t1', 't1', -1); bne('t1', 'zero', 'sound')
li('t9', 0xa4500000); li('t0', 48681812 // RATE - 1); sw('t0', 16, 't9'); addiu('t0', 'zero', 15); sw('t0', 20, 't9'); sw('k0', 8, 't9')
message(0x00000000, 0x02080400, 0xffffffff, 0xffffffff, 0xfe000000); ask_pif('read')
lw('s2', 8, 's6'); lw('s3', 12, 's6')
addiu('t0', 'zero', -1); bne('s2', 't0', 'inside'); addiu('s2', 'zero', 144); addiu('s3', 'zero', 104)
label('inside'); andi('s2', 's2', 0xfe); andi('s3', 's3', 0x7e)

label('picture')
addiu('s4', 's4', 1); andi('t0', 's4', 1); sll('t0', 't0', 18); li('s0', PICTURES); addu('s0', 's0', 't0')
message(0xff010401, 0xffffffff, 0xfe000000); ask_pif('buttons'); lw('a0', 4, 's6')
srl('a1', 'a0', 16)	# the buttons
srl('t0', 'a1', 8); andi('t0', 't0', 1); sll('t0', 't0', 1); addu('s2', 's2', 't0')
srl('t0', 'a1', 9); andi('t0', 't0', 1); sll('t0', 't0', 1); register(35, 's2', 's2', 't0')
srl('t0', 'a1', 10); andi('t0', 't0', 1); sll('t0', 't0', 1); addu('s3', 's3', 't0')
srl('t0', 'a1', 11); andi('t0', 't0', 1); sll('t0', 't0', 1); register(35, 's3', 's3', 't0')
andi('s2', 's2', 0xfe); andi('s3', 's3', 0x7e)
srl('t0', 'a1', 12); andi('t0', 't0', 1); beq('t0', 'zero', 'kept')
message(0x00000000, 0x0a010500, 0, 0, 0xfffe0000); sw('s2', 8, 's6'); sw('s3', 12, 's6'); ask_pif('write')
label('kept')

li('s1', 0xa0000000 | LIST)
li('t1', 0); or_('t1', 't1', 's0'); draw(0xff10013f)
draw(0xed000000, 0x005003c0); draw(0xef300000, 0)
colour(0x0013); draw(0xf64fc3bc, 0)
colour(0xffff); addiu('a2', 'zero', 0); addiu('a3', 'zero', 8); addiu('v0', 'zero', 15)
label('cell'); srlv('t0', 'a1', 'v0'); andi('t0', 't0', 1); beq('t0', 'zero', 'dark')
sll('v1', 'a2', 4); addiu('v1', 'v1', 32); box('v1', 'a3', 12, 8)
label('dark'); addiu('a2', 'a2', 1); addiu('v0', 'v0', -1); addiu('t0', 'zero', 16); bne('a2', 't0', 'cell')
sll('v1', 'a0', 16); sra('v1', 'v1', 24); addiu('v1', 'v1', 156)	# the stick
sll('a3', 'a0', 24); sra('a3', 'a3', 24); addiu('t0', 'zero', 116); register(35, 'a3', 't0', 'a3')
colour(0xffc1); box('v1', 'a3', 8, 8)
colour(0x07c1); andi('t0', 's4', 255); addiu('t0', 't0', 32)	# the bar
sll('t2', 't0', 14); ori('t2', 't2', 227 << 2); li('t1', 32 << 14 | 224 << 2); draw(0xf6000000, None, 't2')
draw(0xe7000000, 0); draw(0xef000cf0, 0x0f0a4000)	# the square: texture times red
draw(0xfc000000 | 1 << 20 | 3 << 15 | 7 << 12 | 7 << 9 | 1 << 5 | 3, 0xf << 28 | 7 << 15 | 7 << 12 | 1 << 9 | 0xf << 24 | 7 << 21 | 7 << 18 | 7 << 6 | 7 << 3 | 1)
draw(0xfa000000, 0xff8080ff); draw(0xfd10001f, TEXTURE); draw(0xf5101000, 0); draw(0xf4000000, 0x0007c07c)
draw(0xe7000000, 0); draw(0xf2000000, 0x0007c07c)
addiu('t2', 's2', 32); sll('t2', 't2', 14); addiu('t3', 's3', 32); sll('t3', 't3', 2); or_('t2', 't2', 't3')
sll('t1', 's2', 14); sll('t3', 's3', 2); or_('t1', 't1', 't3'); draw(0xe4000000, None, 't2')
draw(0, 0x04000400); draw(0xe9000000, 0)
li('t9', 0xa4100000); addiu('t0', 'zero', 0x15); sw('t0', 12, 't9'); li('t0', LIST); sw('t0', 0, 't9')
li('t0', 0x1fffffff); register(36, 't0', 't0', 's1'); sw('t0', 4, 't9')
li('gp', 0xa4300000)	# waits until it is drawn
label('drawn'); lw('t0', 8, 'gp'); andi('t0', 't0', 0x20); beq('t0', 'zero', 'drawn')
addiu('t0', 'zero', 0x800); sw('t0', 0, 'gp')

sw('s0', 4, 's7'); sw('zero', 16, 's7')
label('wait'); lw('t0', 8, 'gp'); andi('t0', 't0', 8); beq('t0', 'zero', 'wait')
li('t9', 0xa4500000); lw('t0', 12, 't9'); lui('t1', 0x8000); register(36, 't0', 't0', 't1'); bne('t0', 'zero', 'full')
li('t0', SOUND); sw('t0', 0, 't9'); addiu('t0', 'zero', SAMPLES * 4); sw('t0', 4, 't9')
label('full'); beq('zero', 'zero', 'picture')

for place, name in jumps: words[place] |= labels[name] - place - 1 & 0xffff
code = struct.pack(f'>{len(words)}I', *words)
assert len(code) <= 4096 - 64, f'{len(code)} bytes do not fit'
header = struct.pack('>IIII8x8x20s8xHBx', 0x80371240, 15, 0x80000400, 0x1444, b'RG TEST GAME'.ljust(20), 0x5247, 0x45)
assert len(header) == 64
with open(sys.argv[1], 'wb') as file: file.write((header + code).ljust(1 << 20, b'\0'))

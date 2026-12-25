#!/usr/bin/env python3
"""GLideN64 for a small in-order CPU. ThreadedVideo: stop the emulator thread from waiting for the OpenGL thread.
Every OpenGL call took a mutex that the OpenGL thread holds while it executes the call, so the
emulator often slept until an ordinary call was done. Only calls that return something need it.
Also: no shared atomic counters for pooled commands (the pool keeps them until exit), and a fast
path for byte-swapped texture copies.      usage: gliden64-speed.py GLideN64/src"""
import sys
S = sys.argv[1] + '/'; T = 'Graphics/OpenGLContext/ThreadedOpenGl/'
def edit(name, *pairs):
	s = open(S + name).read()
	if 'RG34XXSP' in s: return
	for old, new in pairs:
		assert s.count(old) == 1, (name, s.count(old), old)
		s = s.replace(old, new)
	open(S + name, 'w').write(s + '// RG34XXSP: patched by gliden64-speed.py\n')
edit(T + 'opengl_Command.cpp', ('''	void OpenGlCommand::performCommand()
	{
''', '''	void OpenGlCommand::performCommand()
	{
		if (!m_synced) {
			// Nobody waits for it. It may be reused as soon as it has run, so leave it alone after that.
			performCommandSingleThreaded();
			return;
		}
'''), ('''	void OpenGlCommand::waitOnCommand()
	{
''', '''	void OpenGlCommand::waitOnCommand()
	{
		if (!m_synced)
			return;
'''))
edit(T + 'opengl_ObjectPool.h', ('		bool isInUse();\n		void setInUse(bool _inUse);\n',
	'''		bool isInUse() const { return m_inUse.load(std::memory_order_acquire); }
		void setInUse(bool _inUse) { m_inUse.store(_inUse, std::memory_order_release); }
'''), ('	private:\n		std::vector<std::vector<', '''	private:
		// The pool keeps every object until exit, so hand out pointers that don't count references.
		static std::shared_ptr<PoolObject> borrow(const std::shared_ptr<PoolObject> & _object) {
			return std::shared_ptr<PoolObject>(std::shared_ptr<void>(), _object.get());
		}
		std::vector<std::vector<'''))
edit(T + 'opengl_ObjectPool.cpp', ('''	bool PoolObject::isInUse()
	{
		return m_inUse;
	}

	void PoolObject::setInUse(bool _inUse)
	{
		m_inUse = _inUse;
	}

''', ''), ('return currentPool[objectId];', 'return borrow(currentPool[objectId]);'), ('return currentPool[index];', 'return borrow(currentPool[index]);'))
edit(T + 'RingBufferPool.cpp', ('''		return nullptr;
	} else {
		std::unique_lock<std::mutex> lock(m_mutex);
''', '''		return nullptr;
	} else {
		// no lock: the buffer only moves while nothing in it is in use
'''))
edit('convert.cpp', ('#include "convert.h"\n', '#include <cstring>\n#include "convert.h"\n'), ('''	int numDWords = numBytes >> 2;
	while (numDWords--) {
		dest[(destIdx + 3) & destMask] = src[srcIdx++];''', '''	int numDWords = numBytes >> 2;
	const u32 destStart = destIdx & destMask;
	if (numDWords > 0 && ((destMask + 1) & destMask) == 0 && u64(destStart) + u64(numDWords) * 4 <= u64(destMask) + 1) {
		// no wrap-around
		const u8 * from = src + srcIdx;
		u8 * to = dest + destStart;
		for (int i = 0; i < numDWords; ++i) {
			u32 word;
			memcpy(&word, from + i * 4, 4);
			word = __builtin_bswap32(word);
			memcpy(to + i * 4, &word, 4);
		}
		srcIdx += numDWords * 4;
		destIdx += numDWords * 4;
		numDWords = 0;
	}
	while (numDWords--) {
		dest[(destIdx + 3) & destMask] = src[srcIdx++];'''))

# Has the game changed the picture in N64 memory? This compared all of it, for every frame: 150 KB through the
# H700's 256 KB cache, pushing out the game's data. The question is only whether more than 1% differs, so look at
# an evenly spread eighth of it, in whole cache lines (16 words).
edit('FrameBuffer.cpp', ('''			for (s32 x = m_clearParams.ulx; x < m_clearParams.lrx; ++x) {
				if ((dst[x] & 0xFFFEFFFE) != testColor)
					++wrongPixels;
			}
''', '''			for (s32 first = m_clearParams.ulx + ((y * 5) & 7) * 16; first < m_clearParams.lrx; first += 128) {
				const s32 last = min(first + 16, static_cast<s32>(m_clearParams.lrx));
				for (s32 x = first; x < last; ++x)
					wrongPixels += (dst[x] & 0xFFFEFFFE) != testColor;
			}
'''), ('return wrongPixels < (m_endAddress - m_startAddress) / 400;', 'return wrongPixels * 8 < (m_endAddress - m_startAddress) / 400;'),
('''		for (u32 i = 0; i < size_dwords; ++i) {
			if ((pData[start++] & 0xFFFEFFFE) != (pCopy[i] & 0xFFFEFFFE))
				++wrongPixels;
		}
		return wrongPixels < size / 400;''', '''		// Lines of 7 blocks apart, not 8: rows are often a multiple of 8 blocks, and this must not become a column.
		u32 checked = 0;
		for (u32 first = 0; first < size_dwords; first += 7 * 16) {
			const u32 last = min(first + 16, size_dwords);
			for (u32 i = first; i < last; ++i)
				wrongPixels += (pData[start + i] & 0xFFFEFFFE) != (pCopy[i] & 0xFFFEFFFE);
			checked += last - first;
		}
		return wrongPixels < max(1U, checked / 100);'''))

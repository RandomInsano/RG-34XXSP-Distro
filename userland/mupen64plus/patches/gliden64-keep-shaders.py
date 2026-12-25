#!/usr/bin/env python3
"""GLideN64: build a game's shaders before it starts instead of freezing it ~70 ms for each new one.
The list of shaders a game needs (12 bytes each) used to be saved only on a clean exit. Now it is saved whenever a shader is
added, so switching the handheld off loses nothing. At start, lists that came with the emulator are used too:
$N64_SHADERS/<game>.keys and $N64_SHADERS/common.keys.      usage: gliden64-keep-shaders.py GLideN64/src"""
import sys
S = sys.argv[1] + '/'; G = 'Graphics/OpenGLContext/GLSL/glsl_ShaderStorage'
def edit(name, *pairs):
	s = open(S + name).read()
	if 'gliden64-keep-shaders' in s: return
	for old, new in pairs:
		assert s.count(old) == 1, (name, s.count(old), old)
		s = s.replace(old, new)
	open(S + name, 'w').write(s + '// RG34XXSP: patched by gliden64-keep-shaders.py\n')
edit(G + '.h', ('	private:\n', '''	private:
		bool _loadSaved(graphics::Combiners & _combiners);
		bool _addMissing(graphics::Combiners & _combiners, const std::string & _keysFile) const;
'''))
edit(G + '.cpp', ('''bool ShaderStorage::_saveCombinerKeys(const graphics::Combiners & _combiners) const
{
	std::string keysFileName = getStorageFileName(m_glinfo, "keys");
''', '''static std::string s_keysFile;	// where this game's list goes

bool saveShaderKeys(const graphics::Combiners & _combiners, u32 m_keysFormatVersion)
{
	if (s_keysFile.empty())
		return false;
	// Written to a second file first: a power cut must not leave half a list.
	const std::string keysFileName = s_keysFile + ".new";
'''), ('''	keysOut.flush();
	keysOut.close();
	return true;
}
''', '''	keysOut.close();
	return keysOut && std::rename(keysFileName.c_str(), s_keysFile.c_str()) == 0;
}

bool ShaderStorage::_saveCombinerKeys(const graphics::Combiners & _combiners) const
{
	return saveShaderKeys(_combiners, m_keysFormatVersion);
}
'''), ('bool ShaderStorage::loadShadersStorage(graphics::Combiners & _combiners)\n', '''bool ShaderStorage::_addMissing(graphics::Combiners & _combiners, const std::string & _keysFile) const
{
	std::ifstream fin(_keysFile.c_str());
	u32 version = 0, count = 0;
	fin >> std::hex >> version >> count;
	if (!fin || version != m_keysFormatVersion)
		return false;
	const bool hwl = GBI.isHWLSupported();
	bool added = false;
	u64 mux;
	while (count-- > 0 && fin >> std::hex >> mux) {
		const CombinerKey key(mux, false);
		if (_combiners.find(key) != _combiners.end())
			continue;
		GBI.setHWLSupported(key.isHWLSupported());
		graphics::CombinerProgram * pCombiner = Combiner_Compile(key);
		if (pCombiner == nullptr)
			continue;
		pCombiner->update(true);
		_combiners[pCombiner->getKey()] = pCombiner;
		added = true;
	}
	GBI.setHWLSupported(hwl);
	return added;
}

bool ShaderStorage::loadShadersStorage(graphics::Combiners & _combiners)
{
	s_keysFile = getStorageFileName(m_glinfo, "keys");
	if (!_loadSaved(_combiners)) {
		for (auto & c : _combiners)
			delete c.second;
		_combiners.clear();
	}
	bool added = _addMissing(_combiners, s_keysFile);
	if (const char * dir = std::getenv("N64_SHADERS")) {
		added |= _addMissing(_combiners, dir + s_keysFile.substr(s_keysFile.rfind('/')));
		added |= _addMissing(_combiners, std::string(dir) + "/common.keys");
	}
	if (added)
		saveShadersStorage(_combiners);
	return !_combiners.empty();
}

bool ShaderStorage::_loadSaved(graphics::Combiners & _combiners)
'''))
edit('Combiner.cpp', ('void CombinerInfo::setCombine(u64 _mux )\n', 'bool saveShaderKeys(const graphics::Combiners & _combiners, u32 m_keysFormatVersion = 0x05);\n\nvoid CombinerInfo::setCombine(u64 _mux )\n'),
	('	m_combiners[m_pCurrent->getKey()] = m_pCurrent;\n	m_bChanged = true;\n', '''	m_combiners[m_pCurrent->getKey()] = m_pCurrent;
	m_bChanged = true;
	if (config.generalEmulation.enableShadersStorage != 0)
		saveShaderKeys(m_combiners);
'''))

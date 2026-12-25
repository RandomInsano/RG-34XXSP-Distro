#!/usr/bin/env python3
"""GLideN64: let the GPU smooth textures. Usage: gliden64-hardware-filter.py GLideN64/src

With EnableInaccurateTextureCoordinates and bilinearMode=1 the pixel shaders read every texture four times and
blended the four values by hand: the same sum the texture unit does in one read. Textures with levels of detail
were read at five levels (20 reads) although only two are used. On the Mali-G31 this arithmetic was the main cost
of a picture: up to 849 instructions per pixel shader in Perfect Dark.

Now the sampler is set to linear exactly when the old shader blended, and only the levels in use are read.
The texture filter mode is watched as well, because it can change without a change of texture.
"""
import re
import sys

S = sys.argv[1] + '/'
MARK = '// RG34XXSP: patched by gliden64-hardware-filter.py\n'


def edit(name, *pairs):
    s = open(S + name).read()
    if MARK in s:
        return
    for old, new in pairs:
        assert s.count(old) == 1, (name, s.count(old), old)
        s = s.replace(old, new)
    open(S + name, 'w').write(s + MARK)


def shader(*lines):
    return ''.join('\t\t\t\t\t"%s\\n"\n' % l for l in lines)


# --- sampler state
edit('Textures.h', ('	void activateTexture(u32 _t, CachedTexture *_pTexture);\n',
                    '	void activateTexture(u32 _t, CachedTexture *_pTexture);\n'
                    '	bool m_hardwareFilter = false; // set while the textures of a combiner draw are chosen\n'))
edit('Textures.cpp', (
    '			if (bUseLOD) {\n				if (bUseBilinear) {\n',
    '			const bool bHardwareFilter = m_hardwareFilter && config.texture.bilinearMode == BILINEAR_STANDARD &&\n'
    '				config.texture.enableHalosRemoval == 0 && config.texture.anisotropy <= 1;\n'
    '			if (!bUseLOD && bUseBilinear && bHardwareFilter && gDP.otherMode.cycleType <= G_CYC_2CYCLE &&\n'
    '				(_t == 0 ? gDP.otherMode.bi_lerp0 : gDP.otherMode.bi_lerp1) != 0) {\n'
    '				params.minFilter = textureParameters::FILTER_LINEAR;\n'
    '				params.magFilter = textureParameters::FILTER_LINEAR;\n'
    '			}\n'
    '			if (bUseLOD) {\n'
    '				if (bUseBilinear || bHardwareFilter) { // the level of detail shader always blends\n'))
edit('GraphicsDrawer.cpp', (
    '	if (pCurrentCombiner != nullptr) {\n		for (u32 t = 0; t < 2; ++t) {\n			if (pCurrentCombiner->usesTile(t))\n				textureCache().update(t);\n',
    '	if (pCurrentCombiner != nullptr) {\n		for (u32 t = 0; t < 2; ++t) {\n			if (pCurrentCombiner->usesTile(t)) {\n'
    '				textureCache().m_hardwareFilter = true;\n				textureCache().update(t);\n				textureCache().m_hardwareFilter = false;\n			}\n'),
    ('	if ((gSP.changed & CHANGED_TEXTURE) ||\n		(gDP.changed & (CHANGED_TILE | CHANGED_TMEM)) ||\n		cmbInfo.isChanged() ||\n',
     '	static u32 s_textureFilter = ~0u;\n	const bool filterChanged = s_textureFilter != gDP.otherMode.textureFilter;\n	s_textureFilter = gDP.otherMode.textureFilter;\n'
     '	if ((gSP.changed & CHANGED_TEXTURE) ||\n		(gDP.changed & (CHANGED_TILE | CHANGED_TMEM)) ||\n		filterChanged ||\n		cmbInfo.isChanged() ||\n'))

# --- shaders
F = 'Graphics/OpenGLContext/GLSL/glsl_CombinerProgramBuilderFast.cpp'
s = open(S + F).read()
if MARK not in s:
    # 1. one read instead of four
    a = s.index('				case BILINEAR_STANDARD:\n					shaderPart +=\n')
    b = a + len('				case BILINEAR_STANDARD:\n')
    s = s[:b] + ('					if (config.texture.anisotropy <= 1) {\n'
                 '						// The sampler is linear or nearest as the filter mode asks: see TextureCache::activateTexture\n'
                 '						shaderPart += "#define TEX_FILTER(name, tex, texCoord) name = texture(tex, texCoord)	\\n";\n'
                 '						break;\n					}\n') + s[b:]
    # 2. levels of detail: find the two levels first, then read
    old = '				if (config.texture.anisotropy > 1)\n					m_part += "  afGradX = dFdx(vTexCoord0) * uTexScale0; afGradY = dFdy(vTexCoord0) * uTexScale0;	\\n";\n				m_part +=\n					"  READ_TEX_NORMAL(readtex0'
    assert s.count(old) == 1
    p = s.index(old)
    lod = shader(
        '  mediump float fMaxTile = float(uMaxTile);',
        '  mediump vec2 dx = abs(dFdx(vLodTexCoord));',
        '  dx *= uScreenScale;',
        '  mediump float lod = max(dx.x, dx.y);',
        '  bool magnify = lod < 1.0;',
        '  mediump float lod_tile = magnify ? 0.0 : floor(log2(floor(lod)));',
        '  bool distant = lod > 128.0 || lod_tile >= fMaxTile;',
        '  mediump float lod_frac = fract(lod/pow(2.0, lod_tile));',
        '  if (magnify) lod_frac = max(lod_frac, uMinLod);',
        '  if (uTextureDetail == 0) {',
        '    if (distant) lod_frac = 1.0;',
        '    else if (magnify) lod_frac = 0.0;',
        '  }',
        '  if (magnify && ((uTextureDetail & 1) != 0)) lod_frac = 1.0 - lod_frac;',
        '  bool detail = (uTextureDetail & 2) != 0;',
        '  bool first1 = false;	// readtex0 comes from uTex1, level0',
        '  bool second0 = false;	// readtex1 is the same as readtex0',
        '  mediump float level0 = 0.0;',
        '  mediump float level1 = 0.0;',
        '  if (uEnableLod != 0) {',
        '    if (uMaxTile == 0) {',
        '      second0 = !detail;',
        '      first1 = detail && !magnify;',
        '    } else {',
        '      lod_tile = min(lod_tile, fMaxTile - 1.0);',
        '      if (lod_tile < 1.0 && magnify) second0 = uTextureDetail == 0;',
        '      else if (detail) {',
        '        first1 = true;',
        '        level0 = lod_tile;',
        '        level1 = min(fMaxTile - 1.0, lod_tile + 1.0);',
        '      } else if (lod_tile >= 1.0) {',
        '        first1 = true;',
        '        level0 = max(0.0, lod_tile - 1.0);',
        '        level1 = lod_tile;',
        '      }',
        '    }',
        '  }',
        '  readtex0 = first1 ? textureLod(uTex1, texCoord1, level0) : textureLod(uTex0, texCoord0, 0.0);',
        '  readtex1 = second0 ? readtex0 : textureLod(uTex1, texCoord1, level1);',
        '  return lod_frac;',
        '}')
    s = s[:p] + ('				if (config.texture.anisotropy <= 1 && config.texture.bilinearMode != BILINEAR_3POINT && config.texture.enableHalosRemoval == 0) {\n'
                 '					m_part +=\n' + lod + '					;\n					return;\n				}\n') + s[p:]
    open(S + F, 'w').write(s + MARK)

# --- shaders saved by an older version must not be used
name = 'Graphics/OpenGLContext/GLSL/glsl_ShaderStorage.h'
s = open(S + name).read()
if MARK not in s:
    s, n = re.subn(r'(m_formatVersion\s*=\s*)(0x[0-9A-Fa-f]+|\d+)', lambda m: m.group(1) + hex(int(m.group(2), 0) + 0x340000), s)
    assert n == 1, 'shader storage version not found'
    open(S + name, 'w').write(s + MARK)

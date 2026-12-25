# OpenGL ES can only promise RGBA from glReadPixels; GLideN64 asks for RGB, so screenshots came out black.
import sys
p=sys.argv[1]; s=open(p).read()
a="	glReadPixels(0, m_heightOffset, m_screenWidth, m_screenHeight, GL_RGB, GL_UNSIGNED_BYTE, _dest);"
if a in s:
    s=s.replace(a,"""	{
		const size_t n = size_t(m_screenWidth) * m_screenHeight;
		unsigned char * rgba = (unsigned char*)malloc(n * 4), * out = (unsigned char*)_dest;
		if (rgba != nullptr) {
			glReadPixels(0, m_heightOffset, m_screenWidth, m_screenHeight, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
			for (size_t i = 0; i < n; ++i) { out[3*i] = rgba[4*i]; out[3*i+1] = rgba[4*i+1]; out[3*i+2] = rgba[4*i+2]; }
			free(rgba);
		}
	}"""); s="#include <stdlib.h>\n"+s; open(p,"w").write(s)

#!/usr/bin/env python3
"""GLideN64: compile shaders on idle CPU cores. Each compile thread has its own OpenGL context that shares programs with the emulator's.
At start, all shaders a game is known to need are compiled side by side. With the setting AsyncShaderCompilation=True, a shader
that is new during play no longer stops the game: whatever needs it stays invisible for the few pictures until it is ready.
Drawing into anything but the picture on the screen waits instead, because a game may draw that only once and reuse it.
Apply after gliden64-keep-shaders.py.      usage: gliden64-shader-threads.py GLideN64/src"""
import sys
S = sys.argv[1] + '/'; G = 'Graphics/OpenGLContext/GLSL/'
def edit(name, *pairs):
	s = open(S + name).read()
	if 'gliden64-shader-threads' in s: return
	for old, new in pairs:
		assert s.count(old) == 1, (name, s.count(old), old)
		s = s.replace(old, new)
	open(S + name, 'w').write(s + ('# ' if name.endswith('.txt') else '// ') + 'RG34XXSP: patched by gliden64-shader-threads.py\n')

open(S + G + 'glsl_ShaderThreads.h', 'w').write('''// RG34XXSP: added by gliden64-shader-threads.py
#pragma once
#include <memory>
#include <string>
#include <unordered_map>

namespace glsl {

struct ShaderJob {
	std::string source;	// fragment shader
	unsigned vertexShader = 0;
	bool rect = false, textures = false, baryCoords = false, keepBinary = false;
	unsigned program = 0;	// the result
	bool done = false;
	std::unordered_map<std::string, int> uniforms;	// where each one is
};

class ShaderThreads {
public:
	static void captureContext();	// on the thread that owns the emulator's context, right after that was made
	static void start();	// does nothing if they run already
	static void stop();	// finishes the jobs that were added
	static bool running();
	static bool worked();	// running, or was until stop()
	static void add(const std::shared_ptr<ShaderJob> & _job);
	static bool isDone(const std::shared_ptr<ShaderJob> & _job);
	static void wait(const std::shared_ptr<ShaderJob> & _job);

	// Each question to the emulator's own context waits for another thread, and every shader needs over 100 of these answers
	// (16 ms). While a job is set here, they come from what its compile thread wrote down.
	static void answerFrom(const ShaderJob * _job);
	static int uniformLocation(unsigned _program, const char * _name);
};

}
''')
open(S + G + 'glsl_ShaderThreads.cpp', 'w').write('''// RG34XXSP: added by gliden64-shader-threads.py
#include <condition_variable>
#include <deque>
#include <mutex>
#include <thread>
#include <vector>
#include <EGL/egl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <unistd.h>
#include <Log.h>
#include <Graphics/OpenGLContext/GLFunctions.h>
#include <Graphics/OpenGLContext/opengl_Attributes.h>
#include "glsl_ShaderThreads.h"

// The gl... names go through the emulator's command queue. These threads have their own context, so they use the ptr... ones.
namespace glsl {

static const unsigned kThreads = 4;
static EGLDisplay s_display = EGL_NO_DISPLAY;
static EGLContext s_context = EGL_NO_CONTEXT;
static EGLint s_config = 0, s_version = 3;
static EGLenum s_api = EGL_OPENGL_ES_API;

static std::mutex s_mutex;
static std::condition_variable s_wake, s_finished;
static std::deque<std::shared_ptr<ShaderJob>> s_jobs;
static std::vector<std::thread> s_threads;
static unsigned s_starting = 0, s_running = 0;
static bool s_stop = false, s_worked = false;
static PFNGLGETACTIVEUNIFORMPROC ptrGetActiveUniform = nullptr;

void ShaderThreads::captureContext()
{
	s_display = eglGetCurrentDisplay();
	s_context = eglGetCurrentContext();
	if (s_context == EGL_NO_CONTEXT)
		return;
	s_api = eglQueryAPI();
	ptrGetActiveUniform = reinterpret_cast<PFNGLGETACTIVEUNIFORMPROC>(eglGetProcAddress("glGetActiveUniform"));
	eglQueryContext(s_display, s_context, EGL_CONFIG_ID, &s_config);
	eglQueryContext(s_display, s_context, EGL_CONTEXT_CLIENT_VERSION, &s_version);
}

static EGLContext makeContext()
{
	eglBindAPI(s_api);
	const EGLint configAttribs[] = { EGL_CONFIG_ID, s_config, EGL_NONE };
	EGLConfig config = nullptr;
	EGLint count = 0;
	if (s_config != 0 && (!eglChooseConfig(s_display, configAttribs, &config, 1, &count) || count == 0))
		return EGL_NO_CONTEXT;
	const EGLint contextAttribs[] = { EGL_CONTEXT_CLIENT_VERSION, s_version, EGL_NONE };
	EGLContext context = eglCreateContext(s_display, config, s_context, contextAttribs);
	if (context != EGL_NO_CONTEXT && !eglMakeCurrent(s_display, EGL_NO_SURFACE, EGL_NO_SURFACE, context)) {
		eglDestroyContext(s_display, context);
		context = EGL_NO_CONTEXT;
	}
	return context;
}

static void build(ShaderJob & _job)
{
	const GLuint program = ptrCreateProgram();
	_job.program = program;
	GLint status = GL_FALSE;
	const GLchar * source = _job.source.c_str();
	const GLuint shader = ptrCreateShader(GL_FRAGMENT_SHADER);
	ptrShaderSource(shader, 1, &source, nullptr);
	ptrCompileShader(shader);
	// the same as Utils::locateAttributes
	using namespace opengl;
	if (_job.rect) {
		ptrBindAttribLocation(program, rectAttrib::position, "aRectPosition");
		if (_job.baryCoords)
			ptrBindAttribLocation(program, rectAttrib::barycoords, "aBaryCoords");
		if (_job.textures) {
			ptrBindAttribLocation(program, rectAttrib::texcoord0, "aTexCoord0");
			ptrBindAttribLocation(program, rectAttrib::texcoord1, "aTexCoord1");
		}
	} else {
		ptrBindAttribLocation(program, triangleAttrib::position, "aPosition");
		ptrBindAttribLocation(program, triangleAttrib::color, "aColor");
		ptrBindAttribLocation(program, triangleAttrib::numlights, "aNumLights");
		ptrBindAttribLocation(program, triangleAttrib::modify, "aModify");
		if (_job.baryCoords)
			ptrBindAttribLocation(program, triangleAttrib::barycoords, "aBaryCoords");
		if (_job.textures)
			ptrBindAttribLocation(program, triangleAttrib::texcoord, "aTexCoord");
	}
	ptrAttachShader(program, _job.vertexShader);
	ptrAttachShader(program, shader);
	if (_job.keepBinary && ptrProgramParameteri != nullptr)
		ptrProgramParameteri(program, GL_PROGRAM_BINARY_RETRIEVABLE_HINT, GL_TRUE);
	ptrLinkProgram(program);
	ptrGetProgramiv(program, GL_LINK_STATUS, &status);
	if (status == GL_FALSE)
		LOG(LOG_ERROR, "A shader failed to link in a compile thread");
	ptrDeleteShader(shader);
	GLint count = 0;
	ptrGetProgramiv(program, GL_ACTIVE_UNIFORMS, &count);
	for (GLint i = 0; i < count; ++i) {
		char name[256];
		GLint size = 0;
		GLenum type;
		ptrGetActiveUniform(program, static_cast<GLuint>(i), sizeof(name), nullptr, &size, &type, name);
		std::string base(name);
		_job.uniforms[base] = ptrGetUniformLocation(program, name);
		if (base.size() > 3 && base.compare(base.size() - 3, 3, "[0]") == 0) {
			base.resize(base.size() - 3);
			_job.uniforms[base] = _job.uniforms[name];
			for (GLint j = 1; j < size; ++j) {
				const std::string element = base + "[" + std::to_string(j) + "]";
				_job.uniforms[element] = ptrGetUniformLocation(program, element.c_str());
			}
		}
	}
	ptrFlush();
}

static void work()
{
	setpriority(PRIO_PROCESS, static_cast<id_t>(syscall(SYS_gettid)), 10);	// the emulator goes first
	const EGLContext context = makeContext();
	std::unique_lock<std::mutex> lock(s_mutex);
	--s_starting;
	if (context == EGL_NO_CONTEXT) {
		s_finished.notify_all();
		return;
	}
	++s_running;
	s_finished.notify_all();
	for (;;) {
		s_wake.wait(lock, [] { return s_stop || !s_jobs.empty(); });
		if (s_jobs.empty())
			break;
		const std::shared_ptr<ShaderJob> job = s_jobs.front();
		s_jobs.pop_front();
		lock.unlock();
		build(*job);
		lock.lock();
		job->done = true;
		s_finished.notify_all();
	}
	lock.unlock();
	eglMakeCurrent(s_display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
	eglDestroyContext(s_display, context);
	eglReleaseThread();
}

void ShaderThreads::start()
{
	if (!s_threads.empty() || s_context == EGL_NO_CONTEXT)
		return;
	glGetError();	// waits until the vertex shaders, which are queued, are compiled
	std::unique_lock<std::mutex> lock(s_mutex);
	s_stop = false;
	s_running = 0;
	s_starting = kThreads;
	for (unsigned i = 0; i < kThreads; ++i)
		s_threads.emplace_back(work);
	s_finished.wait(lock, [] { return s_running != 0 || s_starting == 0; });
	s_worked = s_running != 0;
	if (!s_worked)
		LOG(LOG_WARNING, "No context for the shader compile threads: shaders are compiled one at a time");
}

void ShaderThreads::stop()
{
	{
		std::lock_guard<std::mutex> lock(s_mutex);
		s_stop = true;
	}
	s_wake.notify_all();
	for (std::thread & t : s_threads)
		t.join();
	s_threads.clear();
	s_running = 0;
}

static const ShaderJob * s_answers = nullptr;	// only for the emulator's thread

void ShaderThreads::answerFrom(const ShaderJob * _job)
{
	s_answers = _job;
}

int ShaderThreads::uniformLocation(unsigned _program, const char * _name)
{
	if (s_answers == nullptr)
		return glGetUniformLocation(_program, _name);
	const auto it = s_answers->uniforms.find(_name);
	return it == s_answers->uniforms.end() ? -1 : it->second;
}

bool ShaderThreads::running()
{
	std::lock_guard<std::mutex> lock(s_mutex);
	return s_running != 0;
}

bool ShaderThreads::worked()
{
	return s_worked;
}

void ShaderThreads::add(const std::shared_ptr<ShaderJob> & _job)
{
	{
		std::lock_guard<std::mutex> lock(s_mutex);
		s_jobs.push_back(_job);
	}
	s_wake.notify_one();
}

bool ShaderThreads::isDone(const std::shared_ptr<ShaderJob> & _job)
{
	std::lock_guard<std::mutex> lock(s_mutex);
	return _job->done;
}

void ShaderThreads::wait(const std::shared_ptr<ShaderJob> & _job)
{
	std::unique_lock<std::mutex> lock(s_mutex);
	s_finished.wait(lock, [&] { return _job->done; });
}

}
''')
edit('CMakeLists.txt', ('  Graphics/OpenGLContext/GLSL/glsl_ShaderStorage.cpp\n', '  Graphics/OpenGLContext/GLSL/glsl_ShaderStorage.cpp\n  Graphics/OpenGLContext/GLSL/glsl_ShaderThreads.cpp\n'))
edit('Graphics/OpenGLContext/ThreadedOpenGl/opengl_WrappedFunctions.h',
	('#include "RingBufferPool.h"\n', '#include "RingBufferPool.h"\n#include "Graphics/OpenGLContext/GLSL/glsl_ShaderThreads.h"\n'),
	('		*m_returnValue = ::CoreVideo_SetVideoMode(m_screenWidth, m_screenHeight, m_bitsPerPixel, m_mode, m_flags);\n\n		initGLFunctions();\n',
	 '		*m_returnValue = ::CoreVideo_SetVideoMode(m_screenWidth, m_screenHeight, m_bitsPerPixel, m_mode, m_flags);\n\n		initGLFunctions();\n		glsl::ShaderThreads::captureContext();\n'))
edit(G + 'glsl_CombinerProgramBuilder.h',
	('#include "glsl_ShaderPart.h"\n', '#include "glsl_ShaderPart.h"\n#include "glsl_ShaderThreads.h"\n'),
	('		GLuint program = 0;\n		CombinerInputs inputs;\n', '		GLuint program = 0;\n		CombinerInputs inputs;\n		std::shared_ptr<ShaderJob> job;	// set if a compile thread makes the program\n'),
	('const CombinerKey & _key, CombinerInputs & _inputs);\n	graphics', 'const CombinerKey & _key, CombinerInputs & _inputs, ShaderJob * _job = nullptr);\n	graphics'))
edit(G + 'glsl_CombinerProgramBuilder.cpp',
	('											CombinerInputs & _inputs)\n', '											CombinerInputs & _inputs,\n											ShaderJob * _job)\n'),
	('''	/* Create shader program */

''', '''	if (_job != nullptr) {
		static GLint maxVertexAttribs = 0;
		if (maxVertexAttribs == 0)
			glGetIntegerv(GL_MAX_VERTEX_ATTRIBS, &maxVertexAttribs);
		_job->source = strFragmentShader;
		_job->rect = bIsRect;
		_job->textures = bUseTextures;
		_job->baryCoords = (bIsRect ? opengl::rectAttrib::barycoords : opengl::triangleAttrib::barycoords) < static_cast<GLuint>(maxVertexAttribs);
		_job->keepBinary = CombinerInfo::get().isShaderCacheSupported();
		if (bIsRect)
			_job->vertexShader = bUseTextures ? _getVertexShaderTexturedRect() : _getVertexShaderRect();
		else
			_job->vertexShader = bUseTextures ? _getVertexShaderTexturedTriangle() : _getVertexShaderTriangle();
		_inputs = combinerInputs;
		return 0;
	}

	/* Create shader program */

'''),
	('#include "glsl_Utils.h"\n', '#include <Graphics/OpenGLContext/opengl_Attributes.h>\n#include "glsl_Utils.h"\n'),
	('	pending.program = _createProgram(_color, _alpha, _key, pending.inputs);\n', '''	if (ShaderThreads::running()) {
		pending.job = std::make_shared<ShaderJob>();
		_createProgram(_color, _alpha, _key, pending.inputs, pending.job.get());
		ShaderThreads::add(pending.job);
	} else
		pending.program = _createProgram(_color, _alpha, _key, pending.inputs);
'''),
	('		if (!_wait && m_parallelShaderCompile) {\n', '''		if (it->job) {
			if (_wait)
				ShaderThreads::wait(it->job);
			ready = ShaderThreads::isDone(it->job);
			if (ready)
				it->program = it->job->program;
		} else if (!_wait && m_parallelShaderCompile) {
'''),
	('			_compiled[it->key] = _finishProgram(it->program, it->key, it->inputs);\n', '''			ShaderThreads::answerFrom(it->job.get());
			_compiled[it->key] = _finishProgram(it->program, it->key, it->inputs);
			ShaderThreads::answerFrom(nullptr);
'''),
	('	for (const PendingCombinerProgram & pending : m_pendingPrograms)\n		glDeleteProgram(pending.program);\n', '''	for (const PendingCombinerProgram & pending : m_pendingPrograms) {
		if (pending.job)
			ShaderThreads::wait(pending.job);
		glDeleteProgram(pending.job ? pending.job->program : pending.program);
	}
'''))
edit(G + 'glsl_ShaderStorage.cpp',
	# Loading or saving GLideN64's own binaries takes 16 ms each. Compiling from the list with Mesa's cache takes 2 ms, so they are only
	# used if there are no threads.
	('	if (!_loadSaved(_combiners)) {\n', '	ShaderThreads::start();\n	if (!ShaderThreads::running() && !_loadSaved(_combiners)) {\n'),
	('	if (gfxContext.isCombinerProgramBuilderObsolete())\n', '	if (ShaderThreads::worked())\n		return true;\n\n	if (gfxContext.isCombinerProgramBuilderObsolete())\n'),
	('bool ShaderStorage::_loadFromCombinerKeys(graphics::Combiners & _combiners)\n{\n', 'bool ShaderStorage::_loadFromCombinerKeys(graphics::Combiners & _combiners)\n{\n	return false;	// _addMissing does this, on several cores\n'),
	('	bool added = false;\n	u64 mux;\n', '	graphics::Combiners compiled;\n	std::set<CombinerKey> asked;\n	u64 mux;\n'),
	('''		if (_combiners.find(key) != _combiners.end())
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
''', '''		if (_combiners.find(key) != _combiners.end() || !asked.insert(key).second)
			continue;
		GBI.setHWLSupported(key.isHWLSupported());
		Combiner_Compile_Async(key);
	}
	GBI.setHWLSupported(hwl);
	gfxContext.getCompiledCombinerPrograms(compiled, true);
	for (auto & c : compiled) {
		c.second->update(true);
		_combiners[c.first] = c.second;
	}
	return !compiled.empty();
'''),
	('#include "glsl_ShaderStorage.h"\n', '#include "glsl_ShaderStorage.h"\n#include "glsl_ShaderThreads.h"\n#include <set>\n'))
edit(G + 'glsl_CombinerProgramUniformFactoryCommon.h', ('A.loc = glGetUniformLocation(_program, #A);', 'A.loc = ShaderThreads::uniformLocation(_program, #A);'),
	('#pragma once\n', '#pragma once\n#include "glsl_ShaderThreads.h"\n'))
s = open(S + G + 'glsl_CombinerProgramUniformFactoryCommon.cpp').read()
open(S + G + 'glsl_CombinerProgramUniformFactoryCommon.cpp', 'w').write(s.replace('.loc = glGetUniformLocation(', '.loc = ShaderThreads::uniformLocation('))
edit('Graphics/OpenGLContext/opengl_ContextImpl.cpp',
	('		return m_glInfo.parallelShaderCompile;\n', '		return true;	// glsl_ShaderThreads.cpp does it\n'))
edit('Combiner.h',
	('	void processPendingCombiners(bool _wait = false);\n', '''	void processPendingCombiners(bool _wait = false);

	// True if the shader for what is about to be drawn is still being compiled. Then don't draw it, and leave all changed flags alone.
	bool skipDraw(DrawingState _drawingState);
'''))
edit('Combiner.cpp',
	('void CombinerInfo::update()\n', '''bool CombinerInfo::skipDraw(DrawingState _drawingState)
{
	if (!m_bAsyncCompilation || m_pCurrent == nullptr)
		return false;
	setPolygonMode(_drawingState);
	u64 mux = gDP.combine.mux;
	if (gDP.otherMode.cycleType == G_CYC_COPY)
		mux = EncodeCombineMode(0, 0, 0, TEXEL0, 0, 0, 0, TEXEL0, 0, 0, 0, TEXEL0, 0, 0, 0, TEXEL0);
	else if (gDP.otherMode.cycleType == G_CYC_FILL)
		mux = EncodeCombineMode(0, 0, 0, SHADE, 0, 0, 0, SHADE, 0, 0, 0, SHADE, 0, 0, 0, SHADE);
	const CombinerKey key(mux);
	if (m_pCurrent->getKey() == key || m_combiners.find(key) != m_combiners.end())
		return false;
	if (m_pendingCombiners.insert(key).second)
		Combiner_Compile_Async(key);
	if (config.frameBufferEmulation.enable != 0) {
		const FrameBuffer * pBuffer = frameBufferList().getCurrent();
		if (pBuffer == nullptr || pBuffer->isAuxiliary() || pBuffer->m_isDepthBuffer)
			return false;	// setCombine waits for it
	}
	processPendingCombiners();
	return m_combiners.find(key) == m_combiners.end();
}

void CombinerInfo::update()
'''),
	('''		// Schedule asynchronous compilation to avoid stall of the current thread
		// and keep the current program as a dummy substitute.
		// The compiled program will be added to m_combiners in processPendingCombiners(),
		// called when the plugin passes control back to the emulator, see gDPFullSync().
		if (m_pendingCombiners.insert(key).second) {
			Combiner_Compile_Async(key);
		}
		m_bChanged = false;
		return;
''', '''		// Draws that can be left out don't get here, see skipDraw(). This one can't, so wait.
		if (m_pendingCombiners.insert(key).second)
			Combiner_Compile_Async(key);
		processPendingCombiners(true);
		m_pCurrent = m_combiners[key];
		m_bChanged = true;
		return;
'''),
	('		m_pendingCombiners.erase(item.first);\n	}\n', '''		m_pendingCombiners.erase(item.first);
	}
	if (!compiled.empty() && config.generalEmulation.enableShadersStorage != 0)
		saveShaderKeys(m_combiners);
'''),
	('bool saveShaderKeys(const graphics::Combiners & _combiners, u32 m_keysFormatVersion = 0x05);\n', ''),
	('/*---------------CombinerInfo-------------*/\n', 'bool saveShaderKeys(const graphics::Combiners & _combiners, u32 m_keysFormatVersion = 0x05);\n\n/*---------------CombinerInfo-------------*/\n'),
	('		Context::AsyncShaderCompilation;\n', '		Context::AsyncShaderCompilation;\n	if (m_bAsyncCompilation) {\n		glsl::ShaderThreads::start();\n		m_bAsyncCompilation = glsl::ShaderThreads::running();\n	} else\n		glsl::ShaderThreads::stop();\n'),
	('		m_pendingCombiners.clear();\n	}\n', '		m_pendingCombiners.clear();\n	}\n	glsl::ShaderThreads::stop();\n'),
	('#include "Combiner.h"\n', '#include "Combiner.h"\n#include "FrameBuffer.h"\n#include "Graphics/OpenGLContext/GLSL/glsl_ShaderThreads.h"\n'))
edit('GraphicsDrawer.cpp',
	('''	if (triangles.num == 0 || !_canDraw()) {
		triangles.num = 0;
''', '''	const bool skip = triangles.num != 0 && _canDraw() && _skipDraw(DrawingState::Triangle);
	if (triangles.num == 0 || !_canDraw() || skip) {
		if (skip)
			m_modifyVertices = 0;
		triangles.num = 0;
'''),
	('void GraphicsDrawer::drawTriangles()\n', '''bool GraphicsDrawer::_skipDraw(DrawingState _drawingState)
{
	if ((gSP.changed | gDP.changed) == 0)
		return false;	// same shader as for the last draw
	m_texrectDrawer.draw();
	return CombinerInfo::get().skipDraw(_drawingState);
}

void GraphicsDrawer::drawTriangles()
'''),
	('	if (_numVtx == 0 || !_canDraw())\n		return;\n\n	f32 maxY = 0;\n', '	if (_numVtx == 0 || !_canDraw() || _skipDraw(DrawingState::ScreenSpaceTriangle))\n		return;\n\n	f32 maxY = 0;\n'),
	('	if (_numVtx == 0 || !_canDraw())\n		return;\n	_prepareDrawTriangle(DrawingState::Triangle);\n', '''	if (_numVtx == 0 || !_canDraw())
		return;
	if (_skipDraw(DrawingState::Triangle)) {
		m_dmaVerticesNum = 0;
		m_modifyVertices = 0;
		return;
	}
	_prepareDrawTriangle(DrawingState::Triangle);
'''),
	('''	if ((triangles.vertices[_v0].modify & MODIFY_XY) != 0)
		gSP.changed &= ~CHANGED_VIEWPORT;
	if (gSP.changed || gDP.changed)
		_updateStates(DrawingState::Line);
''', '''	if (_skipDraw(DrawingState::Line))
		return;

	if ((triangles.vertices[_v0].modify & MODIFY_XY) != 0)
		gSP.changed &= ~CHANGED_VIEWPORT;
	if (gSP.changed || gDP.changed)
		_updateStates(DrawingState::Line);
'''),
	('''	m_statistics.fillRects++;

	if (!_canDraw())
		return;
''', '''	m_statistics.fillRects++;

	if (!_canDraw() || _skipDraw(DrawingState::Rect))
		return;
'''),
	('''			m_texrectDrawer.draw();
		gSP.changed &= ~CHANGED_GEOMETRYMODE; // Don't update cull mode
''', '''			m_texrectDrawer.draw();
		if (_params.texrectCmd && texturedRectSpecial == nullptr && _canDraw() && _skipDraw(DrawingState::TexRect)) {
			gSP.changed |= CHANGED_GEOMETRYMODE | CHANGED_VIEWPORT;
			return;
		}
		gSP.changed &= ~CHANGED_GEOMETRYMODE; // Don't update cull mode
'''))
edit('GraphicsDrawer.h', ('	bool _canDraw() const;\n', '	bool _canDraw() const;\n	bool _skipDraw(DrawingState _drawingState);	// its shader is still being compiled\n'))

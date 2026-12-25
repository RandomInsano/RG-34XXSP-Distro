/* Runs one game in a libretro emulator, with the pause menu, save states and the battery notice.
 * The menus start it as a separate program, so that a crash here ends only the game. */
#include "front.h"
#include <alsa/asoundlib.h>
#include <dirent.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <libretro.h>
#include <math.h>
#include <stdarg.h>
#include <time.h>
#include <unistd.h>
#include <zlib.h>

#define CORE(X) X(void, init, (void)) X(void, deinit, (void)) X(void, get_system_info, (struct retro_system_info *)) \
	X(void, get_system_av_info, (struct retro_system_av_info *)) X(void, set_environment, (retro_environment_t)) \
	X(void, set_video_refresh, (retro_video_refresh_t)) X(void, set_audio_sample, (retro_audio_sample_t)) \
	X(void, set_audio_sample_batch, (retro_audio_sample_batch_t)) X(void, set_input_poll, (retro_input_poll_t)) \
	X(void, set_input_state, (retro_input_state_t)) X(void, set_controller_port_device, (unsigned, unsigned)) X(void, run, (void)) \
	X(size_t, serialize_size, (void)) X(bool, serialize, (void *, size_t)) X(bool, unserialize, (const void *, size_t)) \
	X(bool, load_game, (const struct retro_game_info *)) X(void, unload_game, (void)) X(void *, get_memory_data, (unsigned)) X(size_t, get_memory_size, (unsigned))
#define X(ret, name, args) static ret (*core_##name) args;
CORE(X)
#undef X

static struct play_args a;
static struct retro_system_av_info av;
static enum retro_pixel_format format = RETRO_PIXEL_FORMAT_0RGB1555;
static char *system_dir, *states_dir;

/* ---- options: every one at its default, which is the first value listed ---- */
static struct { char *key, *value; } option[400];
static int noptions;
static void set_option(const char *key, const char *value, size_t n)
{
	for (int i = 0; i < noptions; i++)
		if (!strcmp(option[i].key, key))
			return;
	if (noptions < 400) {
		option[noptions].key = strdup(key);
		option[noptions++].value = strndup(value, n);
	}
}

/* ---- picture ---- */
static struct image last;		/* what the emulator drew, at its own size */
static bool drawn;
static int vx, vy, vw, vh;

static void video(const void *data, unsigned w, unsigned h, size_t pitch)
{
	if (!data || data == RETRO_HW_FRAME_BUFFER_VALID || !w || !h || w > 2048 || h > 2048)
		return;
	if ((int)(w * h) > last.w * last.h || !last.px)
		last.px = realloc(last.px, (size_t)w * h * 4);
	last.w = w, last.h = h;
	for (unsigned y = 0; y < h; y++) {
		const void *line = (const char *)data + y * pitch;
		color *out = last.px + y * w;
		if (format == RETRO_PIXEL_FORMAT_XRGB8888)
			memcpy(out, line, w * 4);
		else if (format == RETRO_PIXEL_FORMAT_RGB565)
			for (unsigned x = 0; x < w; x++) {
				uint32_t p = ((const uint16_t *)line)[x];
				out[x] = (p & 0xf800) << 8 | (p & 0xe000) << 3 | (p & 0x7e0) << 5 | (p & 0x600) >> 1 | (p & 0x1f) << 3 | (p & 0x1c) >> 2;
			}
		else
			for (unsigned x = 0; x < w; x++) {
				uint32_t p = ((const uint16_t *)line)[x];
				out[x] = (p & 0x7c00) << 9 | (p & 0x7000) << 4 | (p & 0x3e0) << 6 | (p & 0x380) << 1 | (p & 0x1f) << 3 | (p & 0x1c) >> 2;
			}
	}
	drawn = true;
}

static float shape(void)
{
	float r = av.geometry.aspect_ratio;
	return r > 0.2f && r < 5 ? r : a.shape > 0.2f ? a.shape : last.h ? (float)last.w / last.h : 4 / 3.f;
}

/* Enlarges with sharp pixels: only where an edge falls inside a screen pixel are two colors mixed. */
static void steps(int from, int to, uint16_t *at, uint8_t *mixed)
{
	for (int i = 0; i < to; i++) {
		int64_t lo = (int64_t)i * from * 256 / to, hi = (int64_t)(i + 1) * from * 256 / to;
		int s = lo >> 8, e = (hi - 1) >> 8;
		at[i] = s;
		mixed[i] = e > s && s + 1 < from ? (hi - ((int64_t)(s + 1) << 8)) * 255 / (hi - lo) : 0;
	}
}
static inline color blend(color p, color q, unsigned t)
{
	return ((((p & 0xff00ff) * (256 - t) + (q & 0xff00ff) * t) >> 8) & 0xff00ff) | ((((p & 0xff00) * (256 - t) + (q & 0xff00) * t) >> 8) & 0xff00);
}
static void enlarge(void)
{
	static uint16_t ax[W], ay[H];
	static uint8_t mx[W], my[H];
	static color rows[2][W];
	static int sw, sh, sx, sy;
	if (!last.w)
		return;
	float r = shape();
	vh = H, vw = (int)(H * r + 0.5f);
	if (vw > W)
		vw = W, vh = (int)(W / r + 0.5f);
	vx = (W - vw) / 2, vy = (H - vh) / 2;
	if (sw != last.w || sh != last.h || sx != vw || sy != vh) {
		memset(screen, 0, sizeof(screen));
		steps(last.w, vw, ax, mx), steps(last.h, vh, ay, my);
		sw = last.w, sh = last.h, sx = vw, sy = vh;
	}
	int have[2] = { -1, -1 };
	for (int y = 0; y < vh; y++) {
		color *out = screen + (vy + y) * W + vx;
		int need[2] = { ay[y], my[y] ? ay[y] + 1 : -1 };
		color *line[2] = { 0 };
		for (int k = 0; k < 2; k++) {
			if (need[k] < 0)
				continue;
			int slot = need[k] & 1;
			if (have[slot] != need[k]) {
				const color *in = last.px + need[k] * last.w;
				for (int x = 0; x < vw; x++)
					rows[slot][x] = mx[x] ? blend(in[ax[x]], in[ax[x] + 1], mx[x]) : in[ax[x]];
				have[slot] = need[k];
			}
			line[k] = rows[slot];
		}
		if (!line[1])
			memcpy(out, line[0], vw * 4);
		else
			for (int x = 0; x < vw; x++)
				out[x] = blend(line[0][x], line[1][x], my[y]);
	}
}

/* ---- sound: waiting for the sound card is what keeps the game at the right speed ---- */
#define RATE 48000
static snd_pcm_t *pcm;
static int16_t heard[2 * 8192];
static int nheard;

static size_t sound_batch(const int16_t *data, size_t n)
{
	size_t k = n < (size_t)(8192 - nheard) ? n : (size_t)(8192 - nheard);
	memcpy(heard + 2 * nheard, data, k * 4);
	nheard += k;
	return n;
}
static void sound_one(int16_t l, int16_t r) { int16_t s[2] = { l, r }; sound_batch(s, 1); }

static void open_sound(void)
{
	if (getenv("RG_SILENT") || snd_pcm_open(&pcm, "default", SND_PCM_STREAM_PLAYBACK, 0) < 0) {
		pcm = NULL;
		return;
	}
	if (snd_pcm_set_params(pcm, SND_PCM_FORMAT_S16_LE, SND_PCM_ACCESS_RW_INTERLEAVED, 2, RATE, 1, 70000) < 0)
		snd_pcm_close(pcm), pcm = NULL;
}
static void send_sound(void)
{
	static int16_t out[2 * 40000], prev[2];
	static double at;		/* where in the input we are; -1 is the sample before it */
	double step = av.timing.sample_rate / RATE;
	int n = 0;
	if (step > 0.1 && step < 8)
		for (; at < nheard - 1 && n < 40000; at += step, n++) {
			int i = (int)floor(at);
			float f = at - i;
			const int16_t *p = i < 0 ? prev : heard + 2 * i, *q = heard + 2 * (i + 1);
			out[2 * n] = p[0] + (q[0] - p[0]) * f, out[2 * n + 1] = p[1] + (q[1] - p[1]) * f;
		}
	if (nheard) {
		at -= nheard;
		if (at < -1 || at > step)
			at = -1;
		memcpy(prev, heard + 2 * (nheard - 1), 4);
	}
	nheard = 0;
	for (int w = 0; pcm && w < n;) {
		snd_pcm_sframes_t r = snd_pcm_writei(pcm, out + 2 * w, n - w);
		if (r < 0 && snd_pcm_recover(pcm, r, 1) < 0) {
			snd_pcm_close(pcm);
			pcm = NULL;
		}
		w += r > 0 ? r : 0;
	}
}
static void keep_time(void)	/* without a sound card */
{
	static struct timespec next;
	struct timespec now;
	if (pcm)
		return;
	double fps = av.timing.fps > 1 ? av.timing.fps : 60;
	clock_gettime(CLOCK_MONOTONIC, &now);
	next.tv_nsec += 1e9 / fps;
	if (next.tv_nsec >= 1000000000)
		next.tv_nsec -= 1000000000, next.tv_sec++;
	if (next.tv_sec < now.tv_sec - 1)
		next = now;
	clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &next, NULL);
}

/* ---- buttons ---- */
static void poll_input(void) { }
static int16_t input_state(unsigned port, unsigned device, unsigned index, unsigned id)
{
	static const uint8_t MAP[16] = { K_B, K_Y, K_SELECT, K_START, K_UP, K_DOWN, K_LEFT, K_RIGHT, K_A, K_X, K_L1, K_R1, K_L2, K_R2, K_L3, K_R3 };
	if (port)
		return 0;
	if ((device & RETRO_DEVICE_MASK) == RETRO_DEVICE_JOYPAD) {
		if (id == RETRO_DEVICE_ID_JOYPAD_MASK) {
			int16_t m = 0;
			for (int i = 0; i < 16; i++)
				m |= held[MAP[i]] << i;
			return m;
		}
		return id < 16 && held[MAP[id]];
	}
	if ((device & RETRO_DEVICE_MASK) == RETRO_DEVICE_ANALOG && index < 2 && id < 2)
		return stick[index * 2 + id];
	return 0;
}

/* ---- what emulators may ask for ---- */
static void logger(enum retro_log_level level, const char *f, ...)
{
	va_list v;
	if (level < RETRO_LOG_WARN)
		return;
	va_start(v, f);
	vfprintf(stderr, f, v);
	va_end(v);
}
static bool environment(unsigned cmd, void *data)
{
	switch (cmd) {
	case RETRO_ENVIRONMENT_GET_CAN_DUPE: *(bool *)data = true; return true;
	case RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY: *(const char **)data = system_dir; return true;
	case RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY: *(const char **)data = a.saves; return true;
	case RETRO_ENVIRONMENT_SET_PIXEL_FORMAT: format = *(const enum retro_pixel_format *)data; return format <= RETRO_PIXEL_FORMAT_RGB565;
	case RETRO_ENVIRONMENT_GET_LOG_INTERFACE: ((struct retro_log_callback *)data)->log = logger; return true;
	case RETRO_ENVIRONMENT_SET_GEOMETRY: av.geometry = *(const struct retro_game_geometry *)data; return true;
	case RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO: av = *(const struct retro_system_av_info *)data; return true;
	case RETRO_ENVIRONMENT_GET_INPUT_BITMASKS: return true;
	case RETRO_ENVIRONMENT_GET_AUDIO_VIDEO_ENABLE: if (data) *(int *)data = 3; return true;
	case RETRO_ENVIRONMENT_GET_LANGUAGE: *(unsigned *)data = RETRO_LANGUAGE_ENGLISH; return true;
	case RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE: *(bool *)data = false; return true;
	case RETRO_ENVIRONMENT_SET_VARIABLES:	/* "Description; first|second" */
		for (const struct retro_variable *v = data; v && v->key; v++) {
			const char *s = v->value ? strchr(v->value, ';') : NULL;
			if (!s)
				continue;
			s += 1 + strspn(s + 1, " ");
			set_option(v->key, s, strcspn(s, "|"));
		}
		return true;
	case RETRO_ENVIRONMENT_GET_VARIABLE: {
		struct retro_variable *v = data;
		v->value = NULL;
		for (int i = 0; i < noptions; i++)
			if (!strcmp(option[i].key, v->key))
				v->value = option[i].value;
		return v->value != NULL;
	}
	case RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS: case RETRO_ENVIRONMENT_SET_CONTROLLER_INFO: case RETRO_ENVIRONMENT_SET_MEMORY_MAPS:
	case RETRO_ENVIRONMENT_SET_PERFORMANCE_LEVEL: case RETRO_ENVIRONMENT_SET_SUPPORT_ACHIEVEMENTS: case RETRO_ENVIRONMENT_SET_SUBSYSTEM_INFO:
		return true;
	}
	return false;
}

/* ---- saves ---- */
static char *memory_path;
static void *written;		/* the game's own save, as it is on the card */
static void keep_memory(void)
{
	size_t n = core_get_memory_size(RETRO_MEMORY_SAVE_RAM);
	void *p = core_get_memory_data(RETRO_MEMORY_SAVE_RAM);
	if (!n || !p || !written || !memcmp(p, written, n) || !drive_here())
		return;
	void *copy = malloc(n);
	memcpy(copy, p, n);
	if (write_file(memory_path, copy, n)) {
		free(written);
		written = copy;
	} else
		free(copy);
}
static void load_memory(void)
{
	size_t n = core_get_memory_size(RETRO_MEMORY_SAVE_RAM), len = 0;
	void *p = core_get_memory_data(RETRO_MEMORY_SAVE_RAM);
	memory_path = fmt("%s/%s.srm", a.saves, a.version);
	char *s = read_file(memory_path, &len);
	if (n && p) {
		if (s)
			memcpy(p, s, len < n ? len : n);
		written = malloc(n);
		memcpy(written, p, n);
	}
	free(s);
}

static bool load_state(const char *path)
{
	size_t n = core_serialize_size();
	uint32_t size;
	gzFile f = gzopen(path, "rb");
	if (!f)
		return false;
	bool ok = gzread(f, &size, 4) == 4 && size <= 64 << 20;
	n = ok && size > n ? size : n;
	void *s = calloc(1, n + 1);
	ok = ok && gzread(f, s, size) == (int)size && core_unserialize(s, size);
	gzclose(f);
	free(s);
	return ok;
}

static struct save newest;	/* for this disc */
static void find_newest(void)
{
	struct version v = { .name = a.version };
	struct game g = { .id = strstr(a.saves, "/saves/") + 7, .v = &v };
	struct save *s;
	int n = saves_of(&g, 0, a.core, &s);
	free(newest.path);
	newest = (struct save){ 0 };
	for (int i = 0; i < n && !newest.path; i++)
		if (s[i].disc == a.disc) {
			newest = s[i];
			s[i].path = NULL;
		}
	saves_free(s, n);
}
static bool save_state(void)
{
	size_t n = core_serialize_size();
	uint32_t size = n;
	char *s = calloc(1, n + 1);
	if (!n || !core_serialize(s, n) || !drive_here() || make_dirs(states_dir)) {
		free(s);
		return false;
	}
	/* One more than the highest of any disc or emulator */
	int number = 0, x;
	DIR *d = opendir(states_dir);
	struct dirent *e;
	while (d && (e = readdir(d)))
		if (sscanf(e->d_name, "%d-", &x) == 1 && x > number)
			number = x;
	if (d)
		closedir(d);
	char *path = fmt("%s/%04d-d%d-%lld-%s", states_dir, number + 1, a.disc, (long long)time(NULL), a.core);
	char *part = fmt("%s.part", path), *final = fmt("%s.state", path), *shot = fmt("%s.jpg", path);
	gzFile f = gzopen(part, "wb1");
	bool ok = f && gzwrite(f, &size, 4) == 4 && gzwrite(f, s, n) == (int)n;
	ok = f && gzclose(f) == Z_OK && ok;
	int fd = ok ? open(part, O_RDONLY | O_CLOEXEC) : -1;
	ok = fd >= 0 && fsync(fd) == 0;
	if (fd >= 0)
		close(fd);
	if (ok && last.w) {	/* the picture first: a save in the list always has one */
		float r = shape();
		int w = 380, h = w / r;
		if (h > 285)
			h = 285, w = h * r;
		struct image *p = fit_image(&last, w, h);
		save_jpeg(shot, p);
		free_image(p);
	}
	ok = ok && rename(part, final) == 0;
	if (!ok)
		unlink(part), unlink(shot);
	free(path), free(part), free(final), free(shot), free(s);
	if (ok)
		find_newest();
	return ok;
}

/* ---- the game and its pause menu ---- */
static void picture_now(void)
{
	unclip();
	enlarge();
}
/* The bars beside the picture have to be cleaned as well once something was drawn over them */
static void wipe(void)
{
	memset(screen, 0, sizeof(screen));
	picture_now();
}

enum { RESUME, SAVE, LOAD, QUIT };
static int pause_menu(void)
{
	int at = 0;
	const char *saved = "";
	static color behind[W * H];
	keep_memory();
	wipe();
	memcpy(behind, screen, sizeof(screen));
	if (pcm)
		snd_pcm_drop(pcm);
	for (;;) {
		int what[4], n = 0;
		what[n++] = RESUME, what[n++] = SAVE;
		if (newest.path)
			what[n++] = LOAD;
		what[n++] = QUIT;
		memcpy(screen, behind, sizeof(screen));
		fill(0, 0, 330, H, BG, 255);
		text(20, 36, 26, true, TEXT, "Paused", 0);
		text(20, 66, 18, false, DIM, a.title, 290);
		for (int i = 0; i < n; i++) {
			static const char *const LABEL[] = { "Resume", "Save state", "Load state", "Quit game" };
			row(20, 88 + i * 56, 290, 48, LABEL[what[i]], what[i] == SAVE ? saved : what[i] == LOAD ? when_text(&newest) : "", i == at);
		}
		static const struct hint HINTS[] = { { "A", "Select" }, { "B", "Resume" } };
		bottom_bar(HINTS, 2, 255);
		while (!present())
			usleep(2000);
		switch (next_key(1000)) {
		case K_UP: at -= at > 0; break;
		case K_DOWN: at += at < n - 1; break;
		case K_B: case K_MENU: return RESUME;
		case K_QUIT: return QUIT;
		case K_A:
			if (what[at] == LOAD && !load_state(newest.path))
				break;
			if (what[at] != SAVE)
				return what[at];
			saved = save_state() ? "Saved" : "Could not save";
			break;
		default: break;
		}
	}
}

static int run_game(void)
{
	int64_t bar_until = now_ms() + 3000, low_until = 0, kept = now_ms();
	bool warned = false, over = false;
	for (;;) {
		enum key k = next_key(0);
		if (k == K_QUIT || quitting)
			return 0;
		if (k == K_MENU) {
			warned |= low_until != 0;
			low_until = 0;
			if (pause_menu() == QUIT)
				return 0;
			if (pcm)
				snd_pcm_prepare(pcm);
			nheard = 0;
			wipe();
			bar_until = now_ms() + 3000;
			while (held[K_A] || held[K_B])	/* that press was for the menu */
				if (next_key(10) == K_QUIT)
					return 0;
		}
		core_run();
		send_sound();
		keep_time();
		int64_t now = now_ms();
		int level = battery_level();
		if (level >= 0 && level <= 5 && !warned)
			low_until = now + 8000, warned = true;
		if (low_until && now >= low_until)
			low_until = 0;
		if (drawn) {
			int alpha = now < bar_until ? 255 : now < bar_until + 600 ? 255 - (now - bar_until) * 255 / 600 : 0;
			bool cover = alpha > 0 || low_until;
			if (over && !cover)
				memset(screen, 0, sizeof(screen));
			else if (cover)
				fill(0, H - 46, W, 46, 0, 255);
			picture_now();
			if (alpha > 0)
				bottom_bar(&(struct hint){ "MENU", "Pause" }, 1, alpha);
			else if (low_until)
				battery(true);
			over = cover;
			if (present())
				drawn = false;
		}
		if (now - kept > 10000) {	/* the battery may run out before the game is closed */
			keep_memory();
			kept = now;
		}
	}
}

int play_main(int argc, char **argv)
{
	if (argc < 10)
		return 64;
	a = (struct play_args){ .core = argv[0], .rom = argv[1], .saves = argv[2], .version = argv[3], .title = argv[4],
		.state = argv[5][0] ? argv[5] : NULL, .disc = atoi(argv[6]), .discs = atoi(argv[7]), .shape = atof(argv[8]) };
	const char *root = argv[9];
	int hold = open(GAMES, O_RDONLY | O_DIRECTORY | O_CLOEXEC);	/* the drive stays here while a game runs */
	system_dir = fmt("%s/bios", GAMES);
	states_dir = fmt("%s/states/%s", a.saves, a.version);
	make_dirs(system_dir), make_dirs(a.saves);
	ROOT = root;

	char *path = fmt("%s/cores/%s.so", root, a.core);
	void *lib = dlopen(path, RTLD_NOW | RTLD_LOCAL);
	if (!lib) {
		fprintf(stderr, "rg-front: %s\n", dlerror());
		return PLAY_NO_CORE;
	}
#define X(ret, name, args) if (!(core_##name = (ret (*) args)dlsym(lib, "retro_" #name))) return PLAY_NO_CORE;
	CORE(X)
#undef X
	core_set_environment(environment);
	core_init();
	core_set_video_refresh(video), core_set_audio_sample(sound_one), core_set_audio_sample_batch(sound_batch);
	core_set_input_poll(poll_input), core_set_input_state(input_state);

	struct retro_system_info info = { 0 };
	struct retro_game_info game = { .path = a.rom };
	core_get_system_info(&info);
	if (!info.need_fullpath) {
		game.data = read_file(a.rom, &game.size);
		if (!game.data)
			return PLAY_BAD_GAME;
	}
	if (!core_load_game(&game)) {
		fprintf(stderr, "rg-front: %s did not accept %s\n", a.core, a.rom);
		return PLAY_BAD_GAME;
	}
	core_get_system_av_info(&av);
	core_set_controller_port_device(0, RETRO_DEVICE_JOYPAD);
	load_memory();
	find_newest();
	draw_init();
	open_sound();
	device_open();
	if (a.state) {
		/* Some emulators only take a state once the game has started */
		if (!load_state(a.state)) {
			core_run();
			nheard = 0;
			if (!load_state(a.state))
				fprintf(stderr, "rg-front: the save state did not load\n");
		}
	}
	run_game();
	keep_memory();
	memset(screen, 0, sizeof(screen));
	present();
	device_close();
	if (pcm)
		snd_pcm_close(pcm);
	core_unload_game();
	core_deinit();
	if (hold >= 0)
		close(hold);
	return 0;
}

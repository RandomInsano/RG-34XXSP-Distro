/* The screen (KMS, with plain buffers) and the buttons (evdev). With RG_SHOTS set to a folder there is
 * neither: standard input gives "key A", "hold UP 500", "wait 200" or "shot NAME", one per line. */
#include "front.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/input.h>
#include <linux/kd.h>
#include <poll.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>
#include <xf86drm.h>
#include <xf86drmMode.h>
#include <stb/stb_image_write.h>

bool held[NKEYS];
int16_t stick[4];
volatile sig_atomic_t quitting;
static int card = -1, ninputs, tty = -1;
static struct { int fd; int min[4], max[4]; } input[16];
static uint32_t crtc, connector;
static drmModeModeInfo mode;
static struct { uint32_t handle, fb, pitch; uint64_t size; uint8_t *map; } buffer[3];
static int front = -1, pending = -1;
static const char *shots;
static bool blank = true;

static const char *const KEY_NAME[NKEYS] = { "", "UP", "DOWN", "LEFT", "RIGHT", "A", "B", "X", "Y", "L1", "R1", "L2", "R2", "SELECT", "START", "MENU", "L3", "R3", "QUIT" };
static const int CODE[NKEYS] = { 0, BTN_DPAD_UP, BTN_DPAD_DOWN, BTN_DPAD_LEFT, BTN_DPAD_RIGHT, BTN_EAST, BTN_SOUTH, BTN_NORTH, BTN_WEST,
	BTN_TL, BTN_TR, BTN_TL2, BTN_TR2, BTN_SELECT, BTN_START, BTN_MODE, BTN_THUMBL, BTN_THUMBR };

static bool open_screen(void)
{
	for (int i = 0; i < 4; i++) {
		char path[32];
		snprintf(path, sizeof(path), "/dev/dri/card%d", i);
		int fd = open(path, O_RDWR | O_CLOEXEC);
		drmModeRes *res = fd >= 0 ? drmModeGetResources(fd) : NULL;
		for (int k = 0; res && k < res->count_connectors; k++) {
			drmModeConnector *c = drmModeGetConnector(fd, res->connectors[k]);
			if (c && c->connection != DRM_MODE_DISCONNECTED && c->connector_type != DRM_MODE_CONNECTOR_HDMIA && card < 0)
				for (int m = 0; m < c->count_modes; m++)
					if (c->modes[m].hdisplay == W && c->modes[m].vdisplay == H) {
						for (int e = 0; e < c->count_encoders && !crtc; e++) {
							drmModeEncoder *enc = drmModeGetEncoder(fd, c->encoders[e]);
							for (int r = 0; enc && r < res->count_crtcs && !crtc; r++)
								if (enc->possible_crtcs & 1u << r)
									crtc = res->crtcs[r];
							drmModeFreeEncoder(enc);
						}
						connector = c->connector_id, mode = c->modes[m], card = fd;
						break;
					}
			drmModeFreeConnector(c);
		}
		drmModeFreeResources(res);
		if (card >= 0)
			return true;
		if (fd >= 0)
			close(fd);
	}
	return false;
}

static bool open_buffers(void)
{
	for (int i = 0; i < 3; i++) {
		struct drm_mode_create_dumb c = { .width = W, .height = H, .bpp = 32 };
		struct drm_mode_map_dumb m = { 0 };
		if (ioctl(card, DRM_IOCTL_MODE_CREATE_DUMB, &c))
			return false;
		m.handle = buffer[i].handle = c.handle, buffer[i].pitch = c.pitch, buffer[i].size = c.size;
		if (drmModeAddFB(card, W, H, 24, 32, c.pitch, c.handle, &buffer[i].fb) || ioctl(card, DRM_IOCTL_MODE_MAP_DUMB, &m))
			return false;
		buffer[i].map = mmap(NULL, c.size, PROT_READ | PROT_WRITE, MAP_SHARED, card, m.offset);
		if (buffer[i].map == MAP_FAILED)
			return false;
	}
	return true;
}

static void open_inputs(void)
{
	for (int i = 0; i < 32 && ninputs < 16; i++) {
		char path[32];
		unsigned long bits[KEY_MAX / (8 * sizeof(long)) + 1] = { 0 };
		snprintf(path, sizeof(path), "/dev/input/event%d", i);
		int fd = open(path, O_RDONLY | O_NONBLOCK | O_CLOEXEC);
		if (fd < 0)
			continue;
		if (ioctl(fd, EVIOCGBIT(EV_KEY, sizeof(bits)), bits) < 0 || !(bits[BTN_SOUTH / (8 * sizeof(long))] >> (BTN_SOUTH % (8 * sizeof(long))) & 1)) {
			close(fd);
			continue;
		}
		static const int AXES[4] = { ABS_X, ABS_Y, ABS_RX, ABS_RY };
		for (int a = 0; a < 4; a++) {
			struct input_absinfo info = { 0 };
			ioctl(fd, EVIOCGABS(AXES[a]), &info);
			input[ninputs].min[a] = info.minimum, input[ninputs].max[a] = info.maximum;
		}
		input[ninputs++].fd = fd;
	}
}

static void on_signal(int s) { (void)s; quitting = 1; }

void device_open(void)
{
	struct sigaction a = { .sa_handler = on_signal };
	sigaction(SIGTERM, &a, NULL), sigaction(SIGINT, &a, NULL), sigaction(SIGHUP, &a, NULL);
	shots = getenv("RG_SHOTS");
	if (shots)
		return;
	/* The program before may take a moment to let go */
	for (int i = 0; card < 0 && i < 50 && !quitting; i++)
		if (!open_screen())
			usleep(100000);
	if (card < 0) {
		fprintf(stderr, "rg-front: no 720x480 screen\n");
		exit(1);
	}
	for (int i = 0; drmSetMaster(card) && i < 50; i++)
		usleep(20000);
	if (!open_buffers()) {
		perror("rg-front: screen buffers");
		exit(1);
	}
	tty = open("/dev/tty0", O_RDWR | O_CLOEXEC | O_NOCTTY);
	if (tty >= 0)
		ioctl(tty, KDSETMODE, KD_GRAPHICS);
	open_inputs();
	blank = true, front = pending = -1;
}

static void flipped(int fd, unsigned seq, unsigned s, unsigned us, void *data)
{
	(void)fd, (void)seq, (void)s, (void)us, (void)data;
	front = pending;
	pending = -1;
}
static void flip_events(int wait)
{
	drmEventContext ev = { .version = 2, .page_flip_handler = flipped };
	struct pollfd p = { card, POLLIN, 0 };
	while (pending >= 0 && poll(&p, 1, wait) > 0 && (p.revents & POLLIN))
		drmHandleEvent(card, &ev);
}

void device_close(void)
{
	if (shots)
		return;
	flip_events(100);
	for (int i = 0; i < ninputs; i++)
		close(input[i].fd);
	ninputs = 0;
	memset(held, 0, sizeof(held)), memset(stick, 0, sizeof(stick));
	for (int i = 0; i < 3 && card >= 0; i++)
		munmap(buffer[i].map, buffer[i].size);
	if (card >= 0)
		close(card);
	if (tty >= 0) {
		if (quitting)
			ioctl(tty, KDSETMODE, KD_TEXT);
		close(tty);
	}
	card = tty = -1, crtc = 0;
}

bool present(void)
{
	if (shots)
		return true;
	flip_events(0);
	if (pending >= 0)
		return false;
	int b = front == 0 ? 1 : 0;
	for (int y = 0; y < H; y++)
		memcpy(buffer[b].map + y * buffer[b].pitch, screen + y * W, W * 4);
	if (blank) {
		if (drmModeSetCrtc(card, crtc, buffer[b].fb, 0, 0, &connector, 1, &mode))
			perror("rg-front: show");
		else
			blank = false, front = b;
		return true;
	}
	if (drmModePageFlip(card, crtc, buffer[b].fb, DRM_MODE_PAGE_FLIP_EVENT, NULL) == 0)
		pending = b;
	return true;
}

/* ---- buttons ---- */
static enum key queue[32];
static int queued;
static void push(enum key k)
{
	if (queued < 32)
		queue[queued++] = k;
}

static void write_png(void *path, void *data, int size) { write_file(path, data, size); }
static enum key scripted(int timeout)
{
	static int64_t until;
	static enum key down;
	char line[128];
	int n = 0;
	if (until > now_ms()) {
		int64_t left = until - now_ms();
		usleep(1000 * (timeout < 0 || left < timeout ? left : timeout));
		if (until > now_ms())
			return K_NONE;
	}
	if (down)
		held[down] = false, down = K_NONE;
	while (n < 127 && read(0, line + n, 1) == 1 && line[n] != '\n') n++;	/* the rest is for the game */
	line[n] = 0;
	char *arg = strchr(line, ' ');
	if (!n) {
		quitting = 1;
		return K_QUIT;
	}
	arg = arg ? arg + 1 : line + n;
	if (!strncmp(line, "wait", 4))
		until = now_ms() + atoi(arg);
	if (!strncmp(line, "shot", 4)) {
		char *path = fmt("%s/%s.png", shots, arg);
		unsigned char *s = malloc(W * H * 3);
		for (int i = 0; i < W * H; i++)
			s[i * 3] = screen[i] >> 16, s[i * 3 + 1] = screen[i] >> 8, s[i * 3 + 2] = screen[i];
		stbi_write_png_to_func(write_png, path, W, H, 3, s, W * 3);
		free(s), free(path);
	}
	if (!strncmp(line, "key", 3) || !strncmp(line, "hold", 4))
		for (int k = 1; k < NKEYS; k++)
			if (!strncmp(arg, KEY_NAME[k], strlen(KEY_NAME[k])) && (arg[strlen(KEY_NAME[k])] == 0 || arg[strlen(KEY_NAME[k])] == ' ')) {
				if (*line == 'h')
					held[k] = true, down = k, until = now_ms() + atoi(strchr(arg, ' ') ? strchr(arg, ' ') : "100");
				return k;
			}
	return K_NONE;
}

static void press(enum key k, bool down)
{
	if (down && !held[k])
		push(k);
	held[k] = down;
}

static void read_inputs(void)
{
	struct input_event e;
	for (int i = 0; i < ninputs; i++) {
		ssize_t r;
		while ((r = read(input[i].fd, &e, sizeof(e))) == sizeof(e)) {
			if (e.type == EV_KEY && e.value < 2) {
				for (int k = 1; k < K_QUIT; k++)
					if (CODE[k] == e.code)
						press(k, e.value);
			} else if (e.type == EV_ABS) {
				int a = e.code == ABS_X ? 0 : e.code == ABS_Y ? 1 : e.code == ABS_RX ? 2 : e.code == ABS_RY ? 3 : -1;
				if (a < 0 || input[i].max[a] <= input[i].min[a])
					continue;
				int64_t v = ((int64_t)e.value - input[i].min[a]) * 65534 / (input[i].max[a] - input[i].min[a]) - 32767;
				stick[a] = v > -4000 && v < 4000 ? 0 : v;
			}
		}
		if (r < 0 && errno == ENODEV)
			close(input[i].fd), input[i--] = input[--ninputs];
	}
}

enum key next_key(int timeout)
{
	static int64_t repeat;
	static enum key last;
	if (shots)
		return scripted(timeout);
	int64_t end = now_ms() + timeout;
	for (;;) {
		read_inputs();
		if (quitting)
			return K_QUIT;
		if (queued) {
			enum key k = queue[0];
			memmove(queue, queue + 1, --queued * sizeof(*queue));
			last = k >= K_UP && k <= K_RIGHT ? k : K_NONE;
			repeat = now_ms() + 350;
			return k;
		}
		if (last && !held[last])
			last = K_NONE;
		if (last && now_ms() >= repeat) {
			repeat = now_ms() + 75;
			return last;
		}
		int64_t left = end - now_ms();
		if (timeout >= 0 && left <= 0)
			return K_NONE;
		if (last && (timeout < 0 || repeat - now_ms() < left))
			left = repeat - now_ms();
		else if (timeout < 0)
			left = 1000;
		struct pollfd p[16];
		for (int i = 0; i < ninputs; i++)
			p[i] = (struct pollfd){ input[i].fd, POLLIN, 0 };
		poll(p, ninputs, left < 0 ? 0 : left);
	}
}

int battery_level(void)
{
	static char path[300];
	static int level = -1;
	static int64_t read_at;
	const char *fake = getenv("RG_BATTERY");
	if (fake)
		return atoi(fake);
	if (read_at && now_ms() - read_at < 10000)
		return level;
	read_at = now_ms();
	DIR *d = path[0] ? NULL : opendir("/sys/class/power_supply");
	struct dirent *e;
	while (d && (e = readdir(d))) {
		char *type = read_file(tmp("/sys/class/power_supply/%s/type", e->d_name), NULL);
		if (type && !strncmp(type, "Battery", 7))
			snprintf(path, sizeof(path), "/sys/class/power_supply/%s/capacity", e->d_name);
		free(type);
	}
	if (d)
		closedir(d);
	char *s = path[0] ? read_file(path, NULL) : NULL;
	level = s ? atoi(s) : -1;
	free(s);
	return level;
}

/* rgctl: the bits of RG34XX SP hardware control BusyBox has no applet for.
 * Uses only standard evdev and ALSA control ioctls. GPL-2.0-or-later. */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <linux/input.h>
#include <sound/asound.h>

#define BIT_SET(a, n) (((a)[(n) / 8] >> ((n) % 8)) & 1)

static int find_input(int type, int code, int flags)
{
	char path[64];
	for (int i = 0; i < 32; i++) {
		unsigned char bits[KEY_MAX / 8 + 1] = { 0 };
		snprintf(path, sizeof(path), "/dev/input/event%d", i);
		int fd = open(path, flags);
		if (fd < 0)
			continue;
		if (ioctl(fd, EVIOCGBIT(type, sizeof(bits)), bits) >= 0 && BIT_SET(bits, code))
			return fd;
		close(fd);
	}
	return -1;
}

static int cmd_lid(void)
{
	unsigned char sw[SW_MAX / 8 + 1] = { 0 };
	int fd = find_input(EV_SW, SW_LID, O_RDONLY);
	if (fd < 0 || ioctl(fd, EVIOCGSW(sizeof(sw)), sw) < 0) {
		fprintf(stderr, "no lid switch\n");
		return 2;
	}
	puts(BIT_SET(sw, SW_LID) ? "closed" : "open");
	return 0;
}

static int cmd_rumble(int ms)
{
	struct ff_effect e = { .type = FF_RUMBLE, .id = -1 };
	struct input_event ev = { .type = EV_FF, .value = 1 };
	int fd = find_input(EV_FF, FF_RUMBLE, O_RDWR);
	if (fd < 0) {
		fprintf(stderr, "no rumble device\n");
		return 2;
	}
	if (ms < 1 || ms > 10000)
		ms = 300;
	e.u.rumble.strong_magnitude = e.u.rumble.weak_magnitude = 0xffff;
	e.replay.length = ms;
	if (ioctl(fd, EVIOCSFF, &e) < 0) {
		perror("EVIOCSFF");
		return 1;
	}
	ev.code = e.id;
	if (write(fd, &ev, sizeof(ev)) != sizeof(ev)) {
		perror("play");
		return 1;
	}
	usleep(ms * 1000);
	return 0;
}

static int cmd_input(void)
{
	struct pollfd p[32];
	int n = 0;
	for (int i = 0; i < 32; i++) {
		char path[64], name[128] = "?";
		snprintf(path, sizeof(path), "/dev/input/event%d", i);
		int fd = open(path, O_RDONLY);
		if (fd < 0)
			continue;
		ioctl(fd, EVIOCGNAME(sizeof(name)), name);
		printf("event%d: %s\n", i, name);
		p[n].fd = fd;
		p[n++].events = POLLIN;
	}
	if (!n)
		return 2;
	while (poll(p, n, -1) > 0)
		for (int i = 0; i < n; i++) {
			struct input_event ev;
			if (!(p[i].revents & POLLIN) || read(p[i].fd, &ev, sizeof(ev)) != sizeof(ev))
				continue;
			if (ev.type != EV_SYN)
				printf("dev%d type=%u code=0x%x value=%d\n", i, ev.type, ev.code, ev.value);
			fflush(stdout);
		}
	return 0;
}

/* rgctl mixer            list controls
 * rgctl mixer NAME       print value
 * rgctl mixer NAME V|+N|-N   set (clamped to the control's range) */
static int cmd_mixer(const char *name, const char *val)
{
	int fd = open("/dev/snd/controlC0", O_RDWR), rc = 2;
	struct snd_ctl_elem_list l = { 0 };
	if (fd < 0) {
		perror("controlC0");
		return 2;
	}
	if (ioctl(fd, SNDRV_CTL_IOCTL_ELEM_LIST, &l) < 0)
		return 1;
	l.space = l.count;
	l.pids = calloc(l.count, sizeof(*l.pids));
	if (!l.pids || ioctl(fd, SNDRV_CTL_IOCTL_ELEM_LIST, &l) < 0)
		return 1;
	for (unsigned i = 0; i < l.used; i++) {
		struct snd_ctl_elem_info in = { .id = l.pids[i] };
		struct snd_ctl_elem_value v = { .id = l.pids[i] };
		if (name && strcmp(name, (char *)l.pids[i].name))
			continue;
		if (ioctl(fd, SNDRV_CTL_IOCTL_ELEM_INFO, &in) < 0 ||
		    ioctl(fd, SNDRV_CTL_IOCTL_ELEM_READ, &v) < 0)
			continue;
		long lo = 0, hi = 1, cur;
		if (in.type == SNDRV_CTL_ELEM_TYPE_INTEGER) {
			lo = in.value.integer.min;
			hi = in.value.integer.max;
			cur = v.value.integer.value[0];
		} else if (in.type == SNDRV_CTL_ELEM_TYPE_BOOLEAN) {
			cur = v.value.integer.value[0];
		} else if (in.type == SNDRV_CTL_ELEM_TYPE_ENUMERATED) {
			hi = (long)in.value.enumerated.items - 1;
			cur = v.value.enumerated.item[0];
		} else {
			continue;
		}
		rc = 0;
		if (name && val) {
			long want = strtol(val, NULL, 10);
			if (*val == '+' || *val == '-')
				want += cur;
			want = want < lo ? lo : want > hi ? hi : want;
			for (unsigned c = 0; c < in.count && c < 128; c++) {
				if (in.type == SNDRV_CTL_ELEM_TYPE_ENUMERATED)
					v.value.enumerated.item[c] = want;
				else
					v.value.integer.value[c] = want;
			}
			if (ioctl(fd, SNDRV_CTL_IOCTL_ELEM_WRITE, &v) < 0) {
				perror(name);
				return 1;
			}
			cur = want;
		}
		if (name)
			printf("%ld\n", cur);
		else
			printf("%s = %ld (%ld..%ld)\n", in.id.name, cur, lo, hi);
	}
	if (rc)
		fprintf(stderr, "no such control\n");
	return rc;
}

/* Play a quiet sine wave on the first playback device: left, then right, then both. */
static int cmd_tone(int ms)
{
	enum { RATE = 48000 };
	struct snd_pcm_hw_params hw = { .rmask = ~0U };
	static const struct { int param; unsigned val; } want[] = {
		{ SNDRV_PCM_HW_PARAM_CHANNELS, 2 }, { SNDRV_PCM_HW_PARAM_RATE, RATE },
	};
	int fd = open("/dev/snd/pcmC0D0p", O_WRONLY);
	if (fd < 0) {
		perror("pcmC0D0p");
		return 2;
	}
	if (ms < 1 || ms > 5000)
		ms = 500;
	memset(hw.masks, 0xff, sizeof(hw.masks));
	for (unsigned i = 0; i < sizeof(hw.intervals) / sizeof(hw.intervals[0]); i++)
		hw.intervals[i].max = ~0U;
	memset(&hw.masks[SNDRV_PCM_HW_PARAM_ACCESS], 0, sizeof(hw.masks[0]));
	memset(&hw.masks[SNDRV_PCM_HW_PARAM_FORMAT], 0, sizeof(hw.masks[0]));
	hw.masks[SNDRV_PCM_HW_PARAM_ACCESS].bits[0] = 1U << (int)SNDRV_PCM_ACCESS_RW_INTERLEAVED;
	hw.masks[SNDRV_PCM_HW_PARAM_FORMAT].bits[0] = 1U << (int)SNDRV_PCM_FORMAT_S16_LE;
	for (unsigned i = 0; i < 2; i++) {
		struct snd_interval *v = &hw.intervals[want[i].param - SNDRV_PCM_HW_PARAM_FIRST_INTERVAL];
		v->min = v->max = want[i].val;
		v->integer = 1;
	}
	if (ioctl(fd, SNDRV_PCM_IOCTL_HW_PARAMS, &hw) < 0 || ioctl(fd, SNDRV_PCM_IOCTL_PREPARE) < 0) {
		perror("pcm setup");
		return 1;
	}
	int part = RATE / 1000 * ms, total = part * 3, ramp = RATE / 100;
	short *buf = calloc(total, 2 * sizeof(*buf));
	if (!buf)
		return 1;
	for (int i = 0; i < total; i++) {
		int pos = i % part, edge = pos < part - pos ? pos : part - pos;
		double gain = edge < ramp ? (double)edge / ramp : 1;
		short v = 24000 * gain * sin(2 * M_PI * 440 * i / RATE);
		if (i / part != 1)
			buf[2 * i] = v;
		if (i / part != 0)
			buf[2 * i + 1] = v;
	}
	for (int done = 0; done < total;) {
		struct snd_xferi x = { .buf = buf + 2 * done, .frames = total - done };
		if (ioctl(fd, SNDRV_PCM_IOCTL_WRITEI_FRAMES, &x) < 0) {
			perror("pcm write");
			return 1;
		}
		done += x.result;
	}
	if (ioctl(fd, SNDRV_PCM_IOCTL_DRAIN) < 0) {
		perror("pcm drain");
		return 1;
	}
	return 0;
}

int main(int argc, char **argv)
{
	const char *c = argc > 1 ? argv[1] : "";
	if (!strcmp(c, "lid"))
		return cmd_lid();
	if (!strcmp(c, "rumble"))
		return cmd_rumble(argc > 2 ? atoi(argv[2]) : 300);
	if (!strcmp(c, "tone"))
		return cmd_tone(argc > 2 ? atoi(argv[2]) : 500);
	if (!strcmp(c, "input"))
		return cmd_input();
	if (!strcmp(c, "mixer"))
		return cmd_mixer(argc > 2 ? argv[2] : NULL, argc > 3 ? argv[3] : NULL);
	fprintf(stderr, "usage: rgctl lid | rumble [ms] | tone [ms] | input | mixer [name [value|+n|-n]]\n");
	return 64;
}

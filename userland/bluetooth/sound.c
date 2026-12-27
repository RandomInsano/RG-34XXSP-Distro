/* Brings the sound of games to headphones, on a thread of its own.
 *
 * A game sends packets at the pace of the handheld's sound card, and the headphones have a clock of their own. So what
 * waits in between grows or shrinks slowly. The rate is changed a little to keep it at WAIT: by at most 0.5 %, which
 * nobody hears. */
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>
#include "sound.h"

#define ROOM 16384		/* frames; a power of two */
#define WAIT 0.040		/* seconds that wait here */
#define MOST 0.150		/* more than this is dropped, as after a pause in the headphones */
#define PIPE 4096		/* bytes; the kernel makes it a page */

static pthread_t thread;
static atomic_int stopping, gain;	/* gain of 32768 */
static int input = -1, output = -1, control = -1;
static unsigned rate_out, channels_out;
static Frame ring[ROOM];
static uint64_t written;		/* frames ever put in the ring */
static double place;			/* where the next frame comes from, counted the same way */

static void take(const Packet *packet, size_t size) {
	size_t frames = (size - sizeof packet->rate) / sizeof(Frame);
	for (size_t i = 0; i < frames; i++) ring[written++ % ROOM] = packet->frames[i];
}

static int16_t between(int16_t a, int16_t b, double part, int loud) {
	return (int16_t)lrint((a + (b - a) * part) * loud / 32768);
}

/* Makes up to `most` frames for the headphones. */
static size_t make(int16_t *to, size_t most, unsigned rate_in) {
	double waits = (double)written - place, usual = WAIT * rate_in;
	if (waits > MOST * rate_in) { place = (double)written - usual; waits = usual; }
	double off = (waits - usual) / usual;
	double step = (double)rate_in / rate_out * (1 + 0.005 * (off > 1 ? 1 : off < -1 ? -1 : off));
	int loud = atomic_load(&gain);
	size_t made = 0;
	while (made < most && place + 1 < (double)written) {
		uint64_t whole = (uint64_t)place;
		Frame a = ring[whole % ROOM], b = ring[(whole + 1) % ROOM];
		int16_t left = between(a.left, b.left, place - (double)whole, loud), right = between(a.right, b.right, place - (double)whole, loud);
		if (channels_out == 2) { to[2 * made] = left; to[2 * made + 1] = right; }
		else to[made] = (int16_t)((left + right) / 2);
		made++;
		place += step;
	}
	return made;
}

static void *run(void *unused) {
	(void)unused;
	static int16_t out[2 * 512];
	size_t have = 0, sent = 0;	/* bytes */
	unsigned rate_in = 0;
	int is_playing = 0;		/* enough waits, and it goes on until nothing does */
	while (!atomic_load(&stopping)) {
		struct pollfd files[] = { { input, POLLIN, 0 }, { output, is_playing ? POLLOUT : 0, 0 } };
		if (poll(files, 2, 200) < 0 && errno != EINTR) break;
		if (files[1].revents & (POLLERR | POLLHUP | POLLNVAL)) { sound_failed(); break; }
		Packet packet;
		ssize_t size;
		while ((size = recv(input, &packet, sizeof packet, MSG_DONTWAIT)) > (ssize_t)sizeof packet.rate) {
			if (packet.rate < 8000 || packet.rate > 192000) continue;
			if (packet.rate != rate_in) { rate_in = packet.rate; place = (double)written; is_playing = 0; }
			take(&packet, (size_t)size);
		}
		if (!rate_in) continue;
		if (!is_playing && (double)written - place >= WAIT * rate_in) is_playing = 1;
		if (!is_playing || !(files[1].revents & POLLOUT)) continue;
		if (sent == have) {
			sent = 0;
			have = make(out, 512, rate_in) * channels_out * sizeof(int16_t);
			if (!have) { is_playing = 0; continue; }
		}
		ssize_t wrote = write(output, (char *)out + sent, have - sent);
		if (wrote > 0) sent += (size_t)wrote;
		else if (errno != EAGAIN && errno != EINTR) { sound_failed(); break; }
	}
	return NULL;
}

int sound_start(int data, int control_file, unsigned rate, unsigned channels) {
	if (rate < 8000 || rate > 192000 || channels < 1 || channels > 2) return -1;
	struct sockaddr_un at = { .sun_family = AF_UNIX, .sun_path = SOUND_SOCKET };
	unlink(SOUND_SOCKET);
	input = socket(AF_UNIX, SOCK_DGRAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
	if (input < 0 || bind(input, (struct sockaddr *)&at, sizeof at)) { perror("rg-bt: sound"); if (input >= 0) close(input); return -1; }
	fcntl(data, F_SETFL, fcntl(data, F_GETFL) | O_NONBLOCK);
	fcntl(data, F_SETPIPE_SZ, PIPE);	/* what waits there is heard late */
	output = data; control = control_file; rate_out = rate; channels_out = channels;
	written = 0; place = 0;
	atomic_store(&stopping, 0);
	if (!pthread_create(&thread, NULL, run, NULL)) return 0;
	unlink(SOUND_SOCKET); close(input);
	return -1;
}

void sound_stop(void) {
	/* First, so that the game plays on the speaker again */
	unlink(SOUND_SOCKET);
	atomic_store(&stopping, 1);
	pthread_join(thread, NULL);
	close(input); close(output); close(control);
}

/* Each step sounds about as much louder as the one before: 40 dB in all. */
void sound_set_volume(int step, int steps) {
	atomic_store(&gain, step <= 0 ? 0 : (int)lrint(32768 * pow(10, 2.0 * (step - steps) / steps)));
}

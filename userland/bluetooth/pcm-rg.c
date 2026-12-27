/* An ALSA plugin that every game plays through: "type rg" in alsa.conf. It passes the sound on to the sound card, which
 * sets the pace. While headphones are connected (see sound.c), they get the sound and the card gets silence, so a game
 * never notices when they come or go. */
#include <alsa/asoundlib.h>
#include <alsa/pcm_external.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#include "sound.h"

typedef struct { snd_pcm_extplug_t plug; int link; } Rg;

/* Whether headphones listen. One that is too busy loses this bit, but the speaker stays silent. */
static int send_to_headphones(Rg *rg, const Frame *frames, size_t count) {
	static const struct sockaddr_un to = { .sun_family = AF_UNIX, .sun_path = SOUND_SOCKET };
	while (count) {
		Packet packet = { .rate = rg->plug.rate };
		size_t now = count < SOUND_FRAMES ? count : SOUND_FRAMES;
		memcpy(packet.frames, frames, now * sizeof *frames);
		size_t size = sizeof packet.rate + now * sizeof *frames;
		if (sendto(rg->link, &packet, size, MSG_DONTWAIT | MSG_NOSIGNAL, (const struct sockaddr *)&to, sizeof to) < 0 &&
			errno != EAGAIN && errno != ENOBUFS) return 0;
		frames += now;
		count -= now;
	}
	return 1;
}

static snd_pcm_sframes_t transfer(snd_pcm_extplug_t *plug, const snd_pcm_channel_area_t *to, snd_pcm_uframes_t to_at,
		const snd_pcm_channel_area_t *from, snd_pcm_uframes_t from_at, snd_pcm_uframes_t size) {
	const Frame *frames = (const Frame *)((const char *)from->addr + (from->first + from->step * from_at) / 8);
	if (send_to_headphones(plug->private_data, frames, size))
		snd_pcm_areas_silence(to, to_at, 2, size, SND_PCM_FORMAT_S16_LE);
	else
		snd_pcm_areas_copy(to, to_at, from, from_at, 2, size, SND_PCM_FORMAT_S16_LE);
	return size;
}

static int finish(snd_pcm_extplug_t *plug) {
	Rg *rg = plug->private_data;
	close(rg->link);
	free(rg);
	return 0;
}

static const snd_pcm_extplug_callback_t callbacks = { .transfer = transfer, .close = finish };

SND_PCM_PLUGIN_DEFINE_FUNC(rg) {
	snd_config_iterator_t at, next;
	snd_config_t *slave = NULL;
	snd_config_for_each(at, next, conf) {
		snd_config_t *entry = snd_config_iterator_entry(at);
		const char *id;
		if (snd_config_get_id(entry, &id) >= 0 && !strcmp(id, "slave")) slave = entry;
	}
	if (!slave) { SNDERR("rg: no slave"); return -EINVAL; }
	Rg *rg = calloc(1, sizeof *rg);
	if (!rg) return -ENOMEM;
	rg->link = socket(AF_UNIX, SOCK_DGRAM | SOCK_CLOEXEC, 0);
	rg->plug.version = SND_PCM_EXTPLUG_VERSION;
	rg->plug.name = "Speaker or headphones";
	rg->plug.callback = &callbacks;
	rg->plug.private_data = rg;
	int error = snd_pcm_extplug_create(&rg->plug, name, root, slave, stream, mode);
	if (error < 0) { close(rg->link); free(rg); return error; }
	snd_pcm_extplug_set_param(&rg->plug, SND_PCM_EXTPLUG_HW_CHANNELS, 2);
	snd_pcm_extplug_set_slave_param(&rg->plug, SND_PCM_EXTPLUG_HW_CHANNELS, 2);
	snd_pcm_extplug_set_param(&rg->plug, SND_PCM_EXTPLUG_HW_FORMAT, SND_PCM_FORMAT_S16_LE);
	snd_pcm_extplug_set_slave_param(&rg->plug, SND_PCM_EXTPLUG_HW_FORMAT, SND_PCM_FORMAT_S16_LE);
	*pcmp = rg->plug.pcm;
	return 0;
}
SND_PCM_PLUGIN_SYMBOL(rg);

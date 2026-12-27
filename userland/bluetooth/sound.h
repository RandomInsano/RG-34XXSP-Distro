/* The sound on its way from a game to headphones: see sound.c, and pcm-rg.c for the game's side. */
#pragma once
#include <stdint.h>

#define SOUND_SOCKET "/run/rg-bluetooth/sound"
#define SOUND_FRAMES 256	/* the most in one packet */

typedef struct { int16_t left, right; } Frame;
typedef struct { uint32_t rate; Frame frames[SOUND_FRAMES]; } Packet;

/* Takes over both files if it answers 0. */
int sound_start(int data, int control, unsigned rate, unsigned channels);
void sound_stop(void);
void sound_set_volume(int step, int steps);
/* Called from its thread when the headphones do not take the sound any more */
void sound_failed(void);

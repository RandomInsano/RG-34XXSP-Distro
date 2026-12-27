/* The buttons of Nintendo 64 games, from the program that runs Mupen64Plus: rg-front says what each player holds.
 * Mupen64Plus's own input-sdl reads the devices by itself, so it knows nothing of players or of the pause menu. */
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>

#define M64P_PLUGIN_PROTOTYPES 1
#include "m64p_types.h"
#include "m64p_common.h"
#include "m64p_plugin.h"

#define PLAYERS 4
#define MEMORY_CARD 2	/* PLUGIN_MEMPAK */

static CONTROL *controls;
static atomic_uint held[PLAYERS];
static atomic_int is_there[PLAYERS];

/* What a player holds from now on, as in BUTTONS. The first call puts their controller in. */
EXPORT void CALL HoldButtons(int player, unsigned int buttons)
{
	if (player < 0 || player >= PLAYERS) return;
	atomic_store(&held[player], buttons);
	atomic_store(&is_there[player], 1);
}

EXPORT m64p_error CALL PluginStartup(m64p_dynlib_handle core, void *context, void (*debug)(void *, int, const char *))
{
	(void)core; (void)context; (void)debug;
	return M64ERR_SUCCESS;
}

EXPORT m64p_error CALL PluginShutdown(void) { return M64ERR_SUCCESS; }

EXPORT m64p_error CALL PluginGetVersion(m64p_plugin_type *type, int *version, int *api, const char **name, int *able)
{
	if (type) *type = M64PLUGIN_INPUT;
	if (version) *version = 0x010000;
	if (api) *api = 0x020101;
	if (name) *name = "rg-front's buttons";
	if (able) *able = 0;
	return M64ERR_SUCCESS;
}

static void put_in(int player)
{
	controls[player].Present = atomic_load(&is_there[player]);
}

EXPORT void CALL InitiateControllers(CONTROL_INFO info)
{
	controls = info.Controls;
	for (int player = 0; player < PLAYERS; player++) {
		controls[player].Plugin = MEMORY_CARD;
		put_in(player);
	}
}

/* The core looks at Present after every call. */
EXPORT void CALL GetKeys(int player, BUTTONS *keys)
{
	if (player < 0 || player >= PLAYERS || !controls) return;
	put_in(player);
	keys->Value = atomic_load(&held[player]);
}

EXPORT int CALL RomOpen(void) { return 1; }
EXPORT void CALL RomClosed(void) {}
EXPORT void CALL ControllerCommand(int player, unsigned char *command) { (void)player; (void)command; }
EXPORT void CALL ReadController(int player, unsigned char *command) { (void)player; (void)command; }
EXPORT void CALL SDL_KeyDown(int mod, int key) { (void)mod; (void)key; }
EXPORT void CALL SDL_KeyUp(int mod, int key) { (void)mod; (void)key; }
EXPORT void CALL RenderCallback(void) {}
/* For the microphone, which we do not have. */
EXPORT void CALL SendVRUWord(uint16_t length, uint16_t *word, uint8_t lang) { (void)length; (void)word; (void)lang; }
EXPORT void CALL SetMicState(int state) { (void)state; }
EXPORT void CALL ReadVRUResults(uint16_t *error, uint16_t *results, uint16_t *mic, uint16_t *voice, uint16_t *length, uint16_t *matches)
{
	(void)error; (void)results; (void)mic; (void)voice; (void)length; (void)matches;
}
EXPORT void CALL ClearVRUWords(uint8_t length) { (void)length; }
EXPORT void CALL SetVRUWordMask(uint8_t length, uint8_t *mask) { (void)length; (void)mask; }

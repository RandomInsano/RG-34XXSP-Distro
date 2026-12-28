/* The handheld's Bluetooth: runs BlueZ, pairs and connects devices, and brings the sound of games to headphones.
 *
 *   rg-bt serve            runs until SIGTERM; starts dbus-daemon, bluetoothd and bluealsa from its own folder
 *   rg-bt ask COMMAND...   tells the one that runs what to do. Ends with 0 if that worked
 *
 * Commands: look, still, pair ADDRESS, connect ADDRESS, disconnect ADDRESS, forget ADDRESS, louder, quieter, sleep, wake
 *
 * How things are is always in RUN/state, one thing in each line, replaced whenever it changes:
 *   radio on|missing
 *   looking                                      while it looks for devices
 *   volume STEP                                  0 to 10, while headphones play
 *   device ADDRESS KIND STAGE BATTERY NAME       KIND: headphones, speaker or controller; STAGE: connected, saved or new;
 *                                                BATTERY in percent or -; NAME in hexadecimal numbers, or - if a new
 *                                                device has not told it yet
 * The names come from strangers' devices.
 *
 * Games send their sound to RUN/sound (see pcm-rg.c). That socket is only there while headphones listen. */
#include <errno.h>
#include <fcntl.h>
#include <gio/gio.h>
#include <gio/gunixfdlist.h>
#include <glib-unix.h>
#include <math.h>
#include <poll.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>
#include "sound.h"

#define RUN "/run/rg-bluetooth"
#define KEEP "/etc/rg-bluetooth-volume"
#define LAST "/etc/rg-bluetooth-last"	/* the headphones that had the sound last */
#define BLUEZ "org.bluez"
#define ALSA "org.bluealsa"
#define AGENT "/rg/agent"
#define DEVICES_MAX 60		/* new ones in a list; anyone nearby can make up more */
#define ANSWER_MS 30000		/* a device that is off takes this long to give up on */
#define READY_S 10		/* a radio that turns on loads its firmware first, which takes a second */
#define LOOK_S 60		/* looking costs battery and disturbs sound */
#define STEPS 10

static GMainLoop *loop;
static GDBusConnection *bus;
static GDBusObjectManager *bluez, *alsa;
static char *pairing;			/* the object that may pair now */
static gboolean has_agent, is_asleep, calls_last = TRUE;
static guint write_soon, look_end;
static GSList *waiting;			/* what was asked of the radio before it was on */
static char *ears;			/* the PCM that gets the sound */
static int volume = 4;

static void state_changed(void);
static void call_last(void);
static void obey_waiting(void);
static void radio_seen(void);

/* ---- Reading what BlueZ and BlueALSA tell ---- */

static GDBusProxy *proxy(GDBusObjectManager *from, const char *path, const char *interface) {
	return (GDBusProxy *)g_dbus_object_manager_get_interface(from, path, interface);
}

static GVariant *property(GDBusProxy *of, const char *name, const char *type) {
	GVariant *value = g_dbus_proxy_get_cached_property(of, name);
	if (value && !g_variant_is_of_type(value, G_VARIANT_TYPE(type))) g_clear_pointer(&value, g_variant_unref);
	return value;
}

static gboolean is(GDBusProxy *of, const char *name) {
	g_autoptr(GVariant) value = property(of, name, "b");
	return value && g_variant_get_boolean(value);
}

static guint number(GDBusProxy *of, const char *name, guint usual) {
	g_autoptr(GVariant) value = g_dbus_proxy_get_cached_property(of, name);
	if (!value) return usual;
	switch (g_variant_classify(value)) {
	case G_VARIANT_CLASS_BYTE: return g_variant_get_byte(value);
	case G_VARIANT_CLASS_UINT16: return g_variant_get_uint16(value);
	case G_VARIANT_CLASS_UINT32: return g_variant_get_uint32(value);
	default: return usual;
	}
}

static char *text(GDBusProxy *of, const char *name) {
	g_autoptr(GVariant) value = property(of, name, "s");
	return value ? g_variant_dup_string(value, NULL) : NULL;
}

static GDBusProxy *adapter(void) {
	GDBusProxy *found = NULL;
	if (!bluez) return NULL;
	GList *all = g_dbus_object_manager_get_objects(bluez);
	for (GList *one = all; one && !found; one = one->next)
		found = (GDBusProxy *)g_dbus_object_get_interface(one->data, BLUEZ ".Adapter1");
	g_list_free_full(all, g_object_unref);
	return found;
}

/* What it is, or NULL if it is nothing for a game */
static const char *kind(GDBusProxy *device) {
	g_autofree char *icon = text(device, "Icon");
	if (icon && !strcmp(icon, "input-gaming")) return "controller";
	if (icon && !strcmp(icon, "audio-card")) return "speaker";
	if (icon && g_str_has_prefix(icon, "audio-head")) return "headphones";
	if (icon) return NULL;
	g_autoptr(GVariant) services = property(device, "UUIDs", "as");
	if (!services) return NULL;
	g_autofree const char **uuids = g_variant_get_strv(services, NULL);
	for (const char **uuid = uuids; *uuid; uuid++)
		if (g_str_has_prefix(*uuid, "0000110b-")) return "headphones";
	return NULL;
}

/* Its path if BlueZ knows it. The address goes into a path, so it must be one. */
static char *path_of(const char *address) {
	GDBusProxy *radio = adapter();
	if (!radio) return NULL;
	char *path = NULL;
	if (g_regex_match_simple("^([0-9A-F]{2}:){5}[0-9A-F]{2}$", address, 0, 0)) {
		g_autofree char *name = g_strdelimit(g_strdup(address), ":", '_');
		path = g_strdup_printf("%s/dev_%s", g_dbus_proxy_get_object_path(radio), name);
	}
	g_object_unref(radio);
	return path;
}

/* ---- The state for the menus ---- */

static void add_device(GString *to, GDBusObject *object, int *new) {
	g_autoptr(GDBusProxy) device = (GDBusProxy *)g_dbus_object_get_interface(object, BLUEZ ".Device1");
	if (!device) return;
	const char *what = kind(device);
	g_autofree char *address = text(device, "Address"), *name = text(device, "Name");
	gboolean is_saved = is(device, "Paired");
	/* Many only tell their name when they are asked, after ten seconds. Those with a class are real devices that will. */
	if (!what || !address || (!name && !is_saved && !g_dbus_proxy_get_cached_property(device, "Class"))) return;
	if (!is_saved && (++*new > DEVICES_MAX || !g_dbus_proxy_get_cached_property(device, "RSSI"))) return;
	const char *stage = !is_saved ? "new" : is(device, "Connected") ? "connected" : "saved";
	g_string_append_printf(to, "device %s %s %s ", address, what, stage);
	g_autoptr(GDBusProxy) battery = (GDBusProxy *)g_dbus_object_get_interface(object, BLUEZ ".Battery1");
	guint percent = battery ? number(battery, "Percentage", 101) : 101;
	if (percent <= 100) g_string_append_printf(to, "%u ", percent); else g_string_append(to, "- ");
	if (!name && !is_saved) { g_string_append(to, "-\n"); return; }
	for (const unsigned char *c = (unsigned char *)(name ? name : address); *c; c++) g_string_append_printf(to, "%02x", *c);
	g_string_append_c(to, '\n');
}

static gboolean write_state(gpointer unused) {
	(void)unused;
	write_soon = 0;
	radio_seen();
	call_last();
	obey_waiting();
	GString *state = g_string_new(NULL);
	g_autoptr(GDBusProxy) radio = adapter();
	g_string_append(state, radio ? "radio on\n" : "radio missing\n");
	if (radio && is(radio, "Discovering")) g_string_append(state, "looking\n");
	if (ears) g_string_append_printf(state, "volume %d\n", volume);
	if (radio) {
		int new = 0;
		GList *all = g_dbus_object_manager_get_objects(bluez);
		for (GList *one = all; one; one = one->next) add_device(state, one->data, &new);
		g_list_free_full(all, g_object_unref);
	}
	if (!g_file_set_contents(RUN "/state", state->str, state->len, NULL)) g_printerr("rg-bt: cannot write the state\n");
	g_string_free(state, TRUE);
	return G_SOURCE_REMOVE;
}

/* Devices tell how strong they are many times a second. */
static void state_changed(void) { if (!write_soon) write_soon = g_timeout_add(100, write_state, NULL); }

/* ---- The sound ---- */

static void stop_ears(void) {
	if (!ears) return;
	sound_stop();
	g_clear_pointer(&ears, g_free);
	state_changed();
}

static void opened(GObject *source, GAsyncResult *result, gpointer path) {
	g_autoptr(GError) error = NULL;
	g_autoptr(GUnixFDList) files = NULL;
	g_autoptr(GVariant) answer = g_dbus_proxy_call_with_unix_fd_list_finish((GDBusProxy *)source, &files, result, &error);
	g_autofree char *mine = path;
	if (!answer) { g_printerr("rg-bt: sound: %s\n", error->message); return; }
	gint32 at_data, at_control;
	g_variant_get(answer, "(hh)", &at_data, &at_control);
	int data = g_unix_fd_list_get(files, at_data, NULL), control = g_unix_fd_list_get(files, at_control, NULL);
	guint rate = number((GDBusProxy *)source, "Rate", number((GDBusProxy *)source, "Sampling", 44100));
	/* Another one may have come first. */
	if (ears || data < 0 || sound_start(data, control, rate, number((GDBusProxy *)source, "Channels", 2))) {
		if (data >= 0) close(data);
		if (control >= 0) close(control);
		return;
	}
	sound_set_volume(volume, STEPS);
	ears = g_steal_pointer(&mine);
	const char *device = strstr(ears, "dev_");
	if (device && strlen(device) > 21) {
		g_autofree char *address = g_strdelimit(g_strndup(device + 4, 17), "_", ':');
		g_file_set_contents(LAST, address, -1, NULL);
	}
	state_changed();
}

/* Headphones that connected, if none has the sound yet */
static void find_ears(void) {
	if (!alsa || ears || is_asleep) return;
	GList *all = g_dbus_object_manager_get_objects(alsa);
	for (GList *one = all; one; one = one->next) {
		g_autoptr(GDBusProxy) pcm = (GDBusProxy *)g_dbus_object_get_interface(one->data, ALSA ".PCM1");
		g_autofree char *mode = pcm ? text(pcm, "Mode") : NULL;
		const char *path = g_dbus_object_get_object_path(one->data);
		/* Signed, 16 bits, lowest byte first */
		if (!mode || strcmp(mode, "sink") || !strstr(path, "a2dp") || number(pcm, "Format", 0) != 0x8210) continue;
		g_dbus_proxy_call_with_unix_fd_list(pcm, "Open", NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, NULL, opened, g_strdup(path));
		break;
	}
	g_list_free_full(all, g_object_unref);
}

static void pcm_added(GDBusObjectManager *from, GDBusObject *object, gpointer unused) {
	(void)from; (void)object; (void)unused;
	find_ears();
}

static void pcm_removed(GDBusObjectManager *from, GDBusObject *object, gpointer unused) {
	(void)from; (void)unused;
	if (g_strcmp0(ears, g_dbus_object_get_object_path(object))) return;
	stop_ears();
	find_ears();
}

/* From the thread of the sound: the headphones do not take it any more */
static gboolean ears_gone(gpointer unused) { (void)unused; stop_ears(); return G_SOURCE_REMOVE; }
void sound_failed(void) { g_idle_add(ears_gone, NULL); }

static void turn_volume(int by) {
	volume = CLAMP(volume + by, 0, STEPS);
	sound_set_volume(volume, STEPS);
	g_autofree char *kept = g_strdup_printf("%d\n", volume);
	g_file_set_contents(KEEP, kept, -1, NULL);
	state_changed();
}

static void called(GObject *source, GAsyncResult *result, gpointer unused) {
	(void)unused;
	g_autoptr(GError) error = NULL;
	g_autoptr(GVariant) ok = g_dbus_proxy_call_finish((GDBusProxy *)source, result, &error);
	if (!ok) g_printerr("rg-bt: the last headphones: %s\n", error->message);
}

/* Headphones that are on already do not look for a handheld that starts or wakes up, so it calls them, once. */
static void call_last(void) {
	g_autoptr(GDBusProxy) radio = adapter();
	if (!calls_last || !alsa || !radio || !is(radio, "Powered")) return;
	calls_last = FALSE;
	g_autofree char *address = NULL;
	if (!g_file_get_contents(LAST, &address, NULL, NULL)) return;
	g_autofree char *path = path_of(address);
	g_autoptr(GDBusProxy) device = path ? proxy(bluez, path, BLUEZ ".Device1") : NULL;
	if (device && is(device, "Paired") && !ears)
		g_dbus_proxy_call(device, "Connect", NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, called, NULL);
}

/* The user does not want them now. */
static void drop_last(const char *path) {
	g_autofree char *address = NULL;
	if (!g_file_get_contents(LAST, &address, NULL, NULL)) return;
	g_autofree char *last = path_of(address);
	if (!g_strcmp0(last, path)) unlink(LAST);
}

/* ---- Commands ---- */

typedef struct { GSocketConnection *asker; char *what, *address, *path; guint give_up; int tries; } Asked;

static void answer(Asked *asked, gboolean ok) {
	/* Whoever asked looks at the state next. */
	if (write_soon) g_source_remove(write_soon);
	write_state(NULL);
	if (asked->give_up) g_source_remove(asked->give_up);
	g_output_stream_write_all(g_io_stream_get_output_stream(G_IO_STREAM(asked->asker)), ok ? "1" : "0", 1, NULL, NULL, NULL);
	g_io_stream_close(G_IO_STREAM(asked->asker), NULL, NULL);
	g_object_unref(asked->asker);
	g_free(asked->what); g_free(asked->address); g_free(asked->path);
	g_free(asked);
}

static void was_set(GObject *source, GAsyncResult *result, gpointer name) {
	(void)source;
	g_autoptr(GError) error = NULL;
	g_autoptr(GVariant) ok = g_dbus_connection_call_finish(bus, result, &error);
	if (!ok) g_printerr("rg-bt: %s: %s\n", (const char *)name, error->message);
}

/* NAME has to stay where it is. */
static void set(const char *path, const char *interface, const char *name, GVariant *value) {
	g_dbus_connection_call(bus, BLUEZ, path, "org.freedesktop.DBus.Properties", "Set",
		g_variant_new("(ssv)", interface, name, value), NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, was_set, (gpointer)name);
}

/* The keys of a device are only kept if the radio was pairable while it paired. Nobody else gets in during that time:
 * the agent only lets the one through that the user chose. */
static void allow_pairing(gboolean allow) {
	g_autoptr(GDBusProxy) radio = adapter();
	if (radio) set(g_dbus_proxy_get_object_path(radio), BLUEZ ".Adapter1", "Pairable", g_variant_new_boolean(allow));
}

/* The handheld sets the pace of every link. Otherwise whoever calls does, such as a speaker that is turned on: with a
 * controller as well, the radio then goes back and forth between two paces, and the sound pops. A speaker refuses to
 * change this later, so it has to hold before anything connects. BlueZ has no setting for it. */
static void lead_links(const char *radio) {
	/* From the kernel's bluetooth/hci.h and hci_sock.h, which the C library does not have */
	struct { uint16_t radio; uint32_t mode; } lead = { .mode = 0x8000 | 0x0001 };	/* HCI_LM_ACCEPT, HCI_LM_MASTER */
	const unsigned long set_link_mode = _IOW('H', 226, int);
	const char *number = strstr(radio, "/hci");
	if (!number) return;
	lead.radio = (uint16_t)g_ascii_strtoull(number + 4, NULL, 10);
	int hci = socket(AF_BLUETOOTH, SOCK_RAW | SOCK_CLOEXEC, 1 /* BTPROTO_HCI */);
	if (hci < 0 || ioctl(hci, set_link_mode, &lead)) perror("rg-bt: leading the links");
	if (hci >= 0) close(hci);
}

/* Nobody can pair with the handheld from outside. BlueZ refuses to be told so before the radio is on. */
static void radio_seen(void) {
	static gboolean was_on;
	g_autoptr(GDBusProxy) radio = adapter();
	gboolean is_on = radio && is(radio, "Powered");
	if (is_on && !was_on) lead_links(g_dbus_proxy_get_object_path(radio));
	if (is_on && !was_on && !pairing) allow_pairing(FALSE);
	was_on = is_on;
}

static gboolean stop_looking(gpointer unused) {
	(void)unused;
	look_end = 0;
	g_autoptr(GDBusProxy) radio = adapter();
	if (radio) g_dbus_proxy_call(radio, "StopDiscovery", NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, NULL, NULL);
	return G_SOURCE_REMOVE;
}
static void still(void) { if (look_end) { g_source_remove(look_end); stop_looking(NULL); } }

/* It did not start to look, so the next one who asks has to try again. */
static void looked(GObject *source, GAsyncResult *result, gpointer data) {
	(void)source;
	g_autoptr(GError) error = NULL;
	g_autoptr(GVariant) ok = g_dbus_connection_call_finish(bus, result, &error);
	if (!ok) {
		g_printerr("rg-bt: looking: %s\n", error->message);
		if (look_end) { g_source_remove(look_end); look_end = 0; }
	}
	answer(data, ok != NULL);
}

static void done(GObject *source, GAsyncResult *result, gpointer data) {
	(void)source;
	g_autoptr(GError) error = NULL;
	g_autoptr(GVariant) ok = g_dbus_connection_call_finish(bus, result, &error);
	if (!ok) g_printerr("rg-bt: %s\n", error->message);
	answer(data, ok != NULL);
}

static void call(Asked *asked, const char *path, const char *interface, const char *method, GVariant *with, GAsyncReadyCallback then) {
	g_dbus_connection_call(bus, BLUEZ, path, interface, method, with, NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, then, asked);
}

static void obey_radio(Asked *asked);

static gboolean try_again(gpointer data) {
	Asked *asked = data;
	g_clear_pointer(&asked->path, g_free);
	obey_radio(asked);
	return G_SOURCE_REMOVE;
}

/* The device may be on its way already, by itself or because the handheld called it. */
static void connected(GObject *source, GAsyncResult *result, gpointer data) {
	(void)source;
	Asked *asked = data;
	g_autoptr(GError) error = NULL;
	g_autoptr(GVariant) ok = g_dbus_connection_call_finish(bus, result, &error);
	if (!ok && strstr(error->message, "InProgress") && ++asked->tries <= ANSWER_MS / 1000) {
		g_timeout_add_seconds(1, try_again, asked);
		return;
	}
	gboolean is_there = ok || strstr(error->message, "AlreadyConnected");
	if (!is_there) g_printerr("rg-bt: connecting: %s\n", error->message);
	answer(asked, is_there);
}

static void paired(GObject *source, GAsyncResult *result, gpointer data) {
	(void)source;
	Asked *asked = data;
	g_autoptr(GError) error = NULL;
	g_autoptr(GVariant) ok = g_dbus_connection_call_finish(bus, result, &error);
	g_clear_pointer(&pairing, g_free);
	allow_pairing(FALSE);
	if (!ok && !strstr(error->message, "AlreadyExists")) {
		g_printerr("rg-bt: pairing: %s\n", error->message);
		answer(asked, FALSE);
		return;
	}
	/* From now on it may connect by itself. */
	set(asked->path, BLUEZ ".Device1", "Trusted", g_variant_new_boolean(TRUE));
	call(asked, asked->path, BLUEZ ".Device1", "Connect", NULL, connected);
}

static void look(Asked *asked, GDBusProxy *radio) {
	if (look_end) { g_source_remove(look_end); look_end = g_timeout_add_seconds(LOOK_S, stop_looking, NULL); answer(asked, TRUE); return; }
	look_end = g_timeout_add_seconds(LOOK_S, stop_looking, NULL);
	/* BlueZ looks for ten seconds, then rests for five. With a filter it does not rest; this one leaves nothing out. */
	GVariantBuilder filter;
	g_variant_builder_init(&filter, G_VARIANT_TYPE("a{sv}"));
	g_variant_builder_add(&filter, "{sv}", "Transport", g_variant_new_string("auto"));
	g_variant_builder_add(&filter, "{sv}", "DuplicateData", g_variant_new_boolean(TRUE));
	g_dbus_connection_call(bus, BLUEZ, g_dbus_proxy_get_object_path(radio), BLUEZ ".Adapter1", "SetDiscoveryFilter",
		g_variant_new("(a{sv})", &filter), NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, was_set, "the filter");
	call(asked, g_dbus_proxy_get_object_path(radio), BLUEZ ".Adapter1", "StartDiscovery", NULL, looked);
}

/* Only one can have the sound. */
static void leave_others(const char *path) {
	g_autoptr(GDBusProxy) wanted = proxy(bluez, path, BLUEZ ".Device1");
	const char *what = wanted ? kind(wanted) : NULL;
	if (!what || !strcmp(what, "controller")) return;
	GList *all = g_dbus_object_manager_get_objects(bluez);
	for (GList *one = all; one; one = one->next) {
		g_autoptr(GDBusProxy) device = (GDBusProxy *)g_dbus_object_get_interface(one->data, BLUEZ ".Device1");
		const char *other = device && is(device, "Connected") ? kind(device) : NULL;
		if (other && strcmp(other, "controller") && strcmp(g_dbus_object_get_object_path(one->data), path))
			g_dbus_proxy_call(device, "Disconnect", NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, NULL, NULL);
	}
	g_list_free_full(all, g_object_unref);
}

static void obey_device(Asked *asked, const char *what, GDBusProxy *radio) {
	const char *path = asked->path;
	if (!strcmp(what, "pair")) {
		if (pairing) { answer(asked, FALSE); return; }
		still();	/* many devices do not answer while the radio looks for others */
		leave_others(path);
		pairing = g_strdup(path);
		allow_pairing(TRUE);
		call(asked, path, BLUEZ ".Device1", "Pair", NULL, paired);
	} else if (!strcmp(what, "connect")) {
		g_autoptr(GDBusProxy) device = proxy(bluez, path, BLUEZ ".Device1");
		const char *mine = device && is(device, "Connected") ? kind(device) : NULL;
		/* It may have come by itself just now, and does not answer a second call. */
		if (mine && (ears || !strcmp(mine, "controller"))) { answer(asked, TRUE); return; }
		still();
		leave_others(path);
		call(asked, path, BLUEZ ".Device1", "Connect", NULL, connected);
	} else if (!strcmp(what, "disconnect")) {
		drop_last(path);
		call(asked, path, BLUEZ ".Device1", "Disconnect", NULL, done);
	} else if (!strcmp(what, "forget")) {
		drop_last(path);
		call(asked, g_dbus_proxy_get_object_path(radio), BLUEZ ".Adapter1", "RemoveDevice", g_variant_new("(o)", path), done);
	} else answer(asked, FALSE);
}

static void power(gboolean on) {
	g_autoptr(GDBusProxy) radio = adapter();
	if (!radio) return;
	const char *path = g_dbus_proxy_get_object_path(radio);
	set(path, BLUEZ ".Adapter1", "Powered", g_variant_new_boolean(on));
}

static gboolean give_up(gpointer data) {
	Asked *asked = data;
	asked->give_up = 0;
	waiting = g_slist_remove(waiting, asked);
	g_printerr("rg-bt: %s: the radio did not turn on\n", asked->what);
	answer(asked, FALSE);
	return G_SOURCE_REMOVE;
}

/* Does what needs a radio that is on, or keeps it until there is one. */
static void obey_radio(Asked *asked) {
	g_autoptr(GDBusProxy) radio = adapter();
	if (!radio || !is(radio, "Powered")) {
		waiting = g_slist_append(waiting, asked);
		if (!asked->give_up) asked->give_up = g_timeout_add_seconds(READY_S, give_up, asked);
		return;
	}
	if (asked->give_up) { g_source_remove(asked->give_up); asked->give_up = 0; }
	if (!strcmp(asked->what, "look")) look(asked, radio);
	else if (asked->address && (asked->path = path_of(asked->address))) obey_device(asked, asked->what, radio);
	else answer(asked, FALSE);
}

static void obey_waiting(void) {
	g_autoptr(GDBusProxy) radio = adapter();
	if (!waiting || !radio || !is(radio, "Powered")) return;
	/* Answering one comes here again. */
	GSList *now = g_steal_pointer(&waiting);
	for (GSList *one = now; one; one = one->next) obey_radio(one->data);
	g_slist_free(now);
}

/* Nobody wants to look any more, so it must not start once the radio is on. */
static void forget_look(void) {
	for (GSList *one = waiting; one; one = one->next) {
		Asked *asked = one->data;
		if (strcmp(asked->what, "look")) continue;
		waiting = g_slist_delete_link(waiting, one);
		answer(asked, FALSE);
		return forget_look();
	}
}

static void obey(GSocketConnection *asker, char **words) {
	Asked *asked = g_new0(Asked, 1);
	asked->asker = asker;
	asked->what = g_strdup(words[0] ? words[0] : "");
	asked->address = g_strdup(words[0] ? words[1] : NULL);
	const char *what = asked->what;
	gboolean ok = TRUE;
	if (!strcmp(what, "louder")) turn_volume(1);
	else if (!strcmp(what, "quieter")) turn_volume(-1);
	else if (!strcmp(what, "sleep") || !strcmp(what, "wake")) {
		is_asleep = !strcmp(what, "sleep");
		if (is_asleep) { forget_look(); still(); stop_ears(); }
		calls_last = !is_asleep;
		power(!is_asleep);
	} else if (!strcmp(what, "still")) { forget_look(); still(); }
	else {
		/* What the user chooses comes before the last headphones. */
		if (!strcmp(what, "pair") || !strcmp(what, "connect")) calls_last = FALSE;
		obey_radio(asked);
		return;
	}
	answer(asked, ok);
}

static gboolean asked(GSocketService *service, GSocketConnection *asker, GObject *source, gpointer unused) {
	(void)service; (void)source; (void)unused;
	char line[128];
	g_socket_set_timeout(g_socket_connection_get_socket(asker), 1);
	gssize size = g_input_stream_read(g_io_stream_get_input_stream(G_IO_STREAM(asker)), line, sizeof line - 1, NULL, NULL);
	if (size <= 0) return TRUE;
	line[size] = 0;
	g_auto(GStrv) words = g_strsplit(g_strchomp(line), " ", 3);
	obey(g_object_ref(asker), words);
	return TRUE;
}

/* ---- The agent: BlueZ asks it whether a device may pair ---- */

static const char AGENT_XML[] = "<node><interface name='org.bluez.Agent1'><method name='Release'/><method name='Cancel'/>"
	"<method name='RequestPinCode'><arg type='o' direction='in'/><arg type='s' direction='out'/></method>"
	"<method name='RequestPasskey'><arg type='o' direction='in'/><arg type='u' direction='out'/></method>"
	"<method name='DisplayPinCode'><arg type='o' direction='in'/><arg type='s' direction='in'/></method>"
	"<method name='DisplayPasskey'><arg type='o' direction='in'/><arg type='u' direction='in'/><arg type='q' direction='in'/></method>"
	"<method name='RequestConfirmation'><arg type='o' direction='in'/><arg type='u' direction='in'/></method>"
	"<method name='RequestAuthorization'><arg type='o' direction='in'/></method>"
	"<method name='AuthorizeService'><arg type='o' direction='in'/><arg type='s' direction='in'/></method></interface></node>";

static void agent(GDBusConnection *on, const char *sender, const char *path, const char *interface, const char *method,
		GVariant *with, GDBusMethodInvocation *call, gpointer unused) {
	(void)on; (void)sender; (void)path; (void)interface; (void)unused;
	const char *device = "";
	if (g_variant_n_children(with)) g_variant_get_child(with, 0, "&o", &device);
	g_autoptr(GDBusProxy) known = proxy(bluez, device, BLUEZ ".Device1");
	gboolean may = !g_strcmp0(device, pairing) || (!strcmp(method, "AuthorizeService") && known && is(known, "Paired"));
	if (!*device) g_dbus_method_invocation_return_value(call, NULL);
	else if (!may) g_dbus_method_invocation_return_dbus_error(call, BLUEZ ".Error.Rejected", "nobody asked for this");
	/* What old headphones without buttons expect */
	else if (!strcmp(method, "RequestPinCode")) g_dbus_method_invocation_return_value(call, g_variant_new("(s)", "0000"));
	else if (!strcmp(method, "RequestPasskey")) g_dbus_method_invocation_return_value(call, g_variant_new("(u)", 0));
	else g_dbus_method_invocation_return_value(call, NULL);
}

static void tell_agent(void) {
	if (has_agent) return;
	has_agent = TRUE;
	g_dbus_connection_call(bus, BLUEZ, "/org/bluez", BLUEZ ".AgentManager1", "RegisterAgent",
		g_variant_new("(os)", AGENT, "NoInputNoOutput"), NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, NULL, NULL);
	g_dbus_connection_call(bus, BLUEZ, "/org/bluez", BLUEZ ".AgentManager1", "RequestDefaultAgent",
		g_variant_new("(o)", AGENT), NULL, G_DBUS_CALL_FLAGS_NONE, ANSWER_MS, NULL, NULL, NULL);
}

/* ---- Starting ---- */

static void object_added(GDBusObjectManager *from, GDBusObject *object, gpointer unused) {
	(void)from; (void)unused;
	g_autoptr(GDBusInterface) radio = g_dbus_object_get_interface(object, BLUEZ ".Adapter1");
	if (radio) { tell_agent(); power(!is_asleep); }
	state_changed();
}

/* The end of a program that this one needs */
static void child_ended(GPid child, int status, gpointer name) {
	g_printerr("rg-bt: %s ended with %d\n", (char *)name, status);
	g_spawn_close_pid(child);
	g_main_loop_quit(loop);
}

static void die_with_me(gpointer unused) { (void)unused; prctl(PR_SET_PDEATHSIG, SIGTERM); }

static GPid start(const char *folder, const char *name, const char *with[]) {
	GPtrArray *line = g_ptr_array_new();
	g_ptr_array_add(line, g_strdup_printf("%s/lib/ld-linux-aarch64.so.1", folder));
	g_ptr_array_add(line, "--library-path");
	g_ptr_array_add(line, g_strdup_printf("%s/lib", folder));
	g_ptr_array_add(line, g_strdup_printf("%s/bin/%s", folder, name));
	for (; *with; with++) g_ptr_array_add(line, (char *)*with);
	g_ptr_array_add(line, NULL);
	GPid child = 0;
	g_autoptr(GError) error = NULL;
	if (g_spawn_async(NULL, (char **)line->pdata, NULL, G_SPAWN_DO_NOT_REAP_CHILD, die_with_me, NULL, &child, &error))
		g_child_watch_add(child, child_ended, (char *)name);
	else { g_printerr("rg-bt: %s\n", error->message); g_main_loop_quit(loop); }
	return child;
}

static void alsa_ready(GObject *source, GAsyncResult *result, gpointer unused) {
	(void)source; (void)unused;
	alsa = g_dbus_object_manager_client_new_finish(result, NULL);
	if (!alsa) return;
	g_signal_connect(alsa, "object-added", G_CALLBACK(pcm_added), NULL);
	g_signal_connect(alsa, "object-removed", G_CALLBACK(pcm_removed), NULL);
	find_ears();
	state_changed();
}

static void alsa_there(GDBusConnection *on, const char *name, const char *owner, gpointer unused) {
	(void)name; (void)owner; (void)unused;
	if (!alsa) g_dbus_object_manager_client_new(on, G_DBUS_OBJECT_MANAGER_CLIENT_FLAGS_DO_NOT_AUTO_START, ALSA, "/org/bluealsa",
		NULL, NULL, NULL, NULL, alsa_ready, NULL);
}

static void bluez_ready(GObject *source, GAsyncResult *result, gpointer folder) {
	(void)source;
	g_autoptr(GError) error = NULL;
	bluez = g_dbus_object_manager_client_new_finish(result, &error);
	if (!bluez) { g_printerr("rg-bt: BlueZ: %s\n", error->message); g_main_loop_quit(loop); return; }
	g_signal_connect(bluez, "object-added", G_CALLBACK(object_added), NULL);
	const char *also[] = { "object-removed", "interface-added", "interface-removed", "interface-proxy-properties-changed" };
	for (guint i = 0; i < G_N_ELEMENTS(also); i++) g_signal_connect(bluez, also[i], G_CALLBACK(state_changed), NULL);
	g_autoptr(GDBusProxy) radio = adapter();
	if (radio) { tell_agent(); power(TRUE); }
	state_changed();
	const char *with[] = { "-p", "a2dp-source", NULL };
	start(folder, "bluealsa", with);
	g_bus_watch_name_on_connection(bus, ALSA, G_BUS_NAME_WATCHER_FLAGS_NONE, alsa_there, NULL, NULL, NULL);
}

static void bluez_there(GDBusConnection *on, const char *name, const char *owner, gpointer folder) {
	(void)name; (void)owner;
	if (!bluez) g_dbus_object_manager_client_new(on, G_DBUS_OBJECT_MANAGER_CLIENT_FLAGS_DO_NOT_AUTO_START, BLUEZ, "/",
		NULL, NULL, NULL, NULL, bluez_ready, folder);
}

static gboolean quit(gpointer unused) { (void)unused; g_main_loop_quit(loop); return G_SOURCE_CONTINUE; }

static GDBusConnection *connect_bus(void) {
	for (int tries = 0; tries < 100; tries++) {
		GDBusConnection *found = g_dbus_connection_new_for_address_sync("unix:path=" RUN "/bus",
			G_DBUS_CONNECTION_FLAGS_AUTHENTICATION_CLIENT | G_DBUS_CONNECTION_FLAGS_MESSAGE_BUS_CONNECTION, NULL, NULL, NULL);
		if (found) return found;
		g_usleep(50000);
	}
	return NULL;
}

static int serve(void) {
	const char *folder = g_getenv("RG_BLUETOOTH_FOLDER") ? g_getenv("RG_BLUETOOTH_FOLDER") : "/opt/bluetooth";
	umask(077);
	signal(SIGPIPE, SIG_IGN);
	g_mkdir(RUN, 0700);
	unlink(RUN "/bus"); unlink(RUN "/ask"); unlink(RUN "/sound");
	g_setenv("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=" RUN "/bus", TRUE);
	g_autofree char *kept = NULL;
	if (g_file_get_contents(KEEP, &kept, NULL, NULL)) volume = CLAMP(atoi(kept), 0, STEPS);
	loop = g_main_loop_new(NULL, FALSE);
	g_unix_signal_add(SIGTERM, quit, NULL);
	g_unix_signal_add(SIGINT, quit, NULL);
	g_autofree char *bus_file = g_strdup_printf("--config-file=%s/data/bus.conf", folder);
	g_autofree char *bluez_file = g_strdup_printf("--configfile=%s/data/main.conf", folder);
	const char *for_bus[] = { bus_file, "--nofork", "--nopidfile", "--nosyslog", NULL };
	GPid bus_child = start(folder, "dbus-daemon", for_bus);
	bus = connect_bus();
	if (!bus) { g_printerr("rg-bt: no bus\n"); return 1; }
	static const GDBusInterfaceVTable calls = { .method_call = agent };
	g_autoptr(GDBusNodeInfo) xml = g_dbus_node_info_new_for_xml(AGENT_XML, NULL);
	g_dbus_connection_register_object(bus, AGENT, xml->interfaces[0], &calls, NULL, NULL, NULL);
	g_bus_watch_name_on_connection(bus, BLUEZ, G_BUS_NAME_WATCHER_FLAGS_NONE, bluez_there, NULL, (gpointer)folder, NULL);
	const char *for_bluez[] = { "-n", bluez_file, "--noplugin=wiimote,hostname,network,sap,midi", NULL };
	GPid bluez_child = start(folder, "bluetoothd", for_bluez);
	g_autoptr(GSocketService) service = g_socket_service_new();
	g_autoptr(GSocketAddress) address = g_unix_socket_address_new(RUN "/ask");
	if (!g_socket_listener_add_address(G_SOCKET_LISTENER(service), address, G_SOCKET_TYPE_STREAM, G_SOCKET_PROTOCOL_DEFAULT, NULL, NULL, NULL)) return 1;
	g_signal_connect(service, "incoming", G_CALLBACK(asked), NULL);
	g_main_loop_run(loop);
	stop_ears();
	/* BlueZ turns the radio off and writes down what it knows. */
	if (bluez_child) kill(bluez_child, SIGTERM);
	g_usleep(500000);
	if (bus_child) kill(bus_child, SIGTERM);
	unlink(RUN "/state");
	return 0;
}

static int ask(char **words) {
	int link = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
	struct sockaddr_un to = { .sun_family = AF_UNIX, .sun_path = RUN "/ask" };
	g_autofree char *line = g_strjoinv(" ", words);
	char reply = '0';
	if (link < 0 || connect(link, (struct sockaddr *)&to, sizeof to)) { fprintf(stderr, "rg-bt: Bluetooth is not running\n"); return 2; }
	if (write(link, line, strlen(line)) < 0 || read(link, &reply, 1) != 1) return 1;
	return reply != '1';
}

int main(int count, char **words) {
	if (count == 2 && !strcmp(words[1], "serve")) return serve();
	if (count >= 3 && !strcmp(words[1], "ask")) return ask(words + 2);
	fprintf(stderr, "usage: rg-bt serve | ask COMMAND [ADDRESS]\n");
	return 64;
}

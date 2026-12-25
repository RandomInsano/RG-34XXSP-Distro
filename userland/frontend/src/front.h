/* rg-front: pick a console, then a game, and play it. GPL-2.0-or-later. */
#pragma once
#define _GNU_SOURCE
#include <limits.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define W 720
#define H 480

/* ---- util.c ---- */
char *fmt(const char *f, ...) __attribute__((format(printf, 1, 2)));	/* a string to free */
const char *tmp(const char *f, ...) __attribute__((format(printf, 1, 2)));	/* one of 32 reused buffers; main thread only */
const char *commas(long n);
const char *size_text(int64_t bytes);
char *read_file(const char *path, size_t *len);		/* with a zero added; NULL if it cannot be read */
bool write_file(const char *path, const void *data, size_t len);	/* all or nothing, also in a power cut */
int make_dirs(const char *path);
int run(char *const argv[], char **out);		/* exit code; output to free if asked for */
void remove_tree(const char *path);
int64_t now_ms(void);
bool ends_with(const char *s, const char *end);		/* ignoring case */
int natural(const char *a, const char *b);		/* 2 before 10, ignoring case and leading punctuation */
extern const char *GAMES;				/* the games drive: /games */
bool drive_here(void);

/* ---- names.c: reading GoodTools, No-Intro and Redump file names ---- */
enum { ENG, SPA, FRE, GER, ITA, POR, BRA, JAP, POL, RUS, DUT, SWE, FIN, NOR, DAN, GRE, KOR, CHI, SER, NLANGS };
extern const char *const LANG_NAME[NLANGS];
enum kind { RELEASE, TRANSLATION, MODIFIED, PROBLEM, NKINDS };
struct note { char tag[48], text[160]; };
struct traits {
	enum kind kind;
	uint32_t speaks;		/* languages, as bits */
	char region[64], label[160];
	float rev;
	int extras;			/* words added to the label */
	bool verified, early, old;
};
void read_name(const char *name, struct traits *t, struct note *notes, int max, int *count);
int disc_of(const char *name, char *without, size_t size);	/* disc number, or 0; the name with that tag removed */
void read_title(const char *name, char *title, char *key, size_t size);	/* to show, and to sort by */

struct prefs {
	int langs[NLANGS], nlangs;	/* the first is preferred */
	int region, newest, ask, translations, modified, problems, covers;
};
extern const char *const REGION_CHOICE[3];
bool hidden_by(const struct traits *t, const struct prefs *p);

/* ---- library.c ---- */
struct emulator { const char *name, *core; };	/* core: cores/NAME.so, or n64:PLUGIN */
struct console {
	const char *id, *folders, *name, *exts;
	bool discs;
	float shape;			/* width to height of the picture */
	const char *covers;		/* repository of box art */
	struct emulator emus[4];
	const char *bios;		/* what it needs in /games/bios, if anything */
};
extern const struct console CONSOLES[];
extern const int NCONSOLES;

struct entry {				/* one disc or cartridge */
	const char *file, *member;	/* path on the drive; name inside it, or NULL if the file is the game */
	int64_t size, upto;		/* unpacked size; bytes to go through to get it */
	bool all;			/* everything in the archive belongs to it */
};
struct version { const char *name; struct traits t; int ndiscs; struct entry *disc; };
struct game {
	const char *id, *folder, *title, *key;	/* id: CONSOLE/FOLDER */
	int con, nversions;
	char letter;
	struct version *v;
	/* what is unpacked, from refresh_ready */
	bool ready; uint32_t have; int have_version; int64_t held;
};
struct library { struct game *g; int n; int first[32], count[32]; void *arena; };	/* sorted by console, then title */
struct library *library_load(bool scan);	/* scan: look at the drive; else use the last list. NULL: unchanged or no drive */
void library_free(struct library *);
void library_ready(struct library *);
struct game *find_game(struct library *, const char *id);
int best_version(const struct game *, const struct prefs *);
bool playable_in(const struct game *, uint32_t langs, const struct prefs *);
bool emulator_here(const struct emulator *);
char *launch_file(const struct game *, int version, int disc);	/* path to free, or NULL */
extern const char *ROOT;		/* this program's folder: cores and data */

/* ---- unpack.c ---- */
struct listing { char *name; int64_t size; };
int list_archive(const char *path, struct listing **out, bool *solid);	/* number of files, or -1 */
struct job {
	char *id, *version; int disc, con;
	char *archive, *member, *stem; bool all; int64_t size, total;
	char **keep; int nkeep;
	int64_t others;			/* what other jobs still have to write */
	bool forward;			/* go on from a save, or play, once done */
	atomic_llong done; atomic_int state; atomic_bool cancel;
	char *gone;			/* games removed to make room, one per line */
	int64_t started, took;
	int number;
};
enum { JOB_RUNNING, JOB_DONE, JOB_DAMAGED, JOB_NO_ROOM, JOB_WRITE, JOB_CANCELLED };
void job_start(struct job *);
void job_free(struct job *);
struct space { int64_t limit, used, free; int share; };
bool space_status(struct space *);
int makes_way(struct library *, int64_t need, const char *const *keep, int nkeep, struct game **out, int max);

/* ---- state.c: choices and history, kept with the saves ---- */
void state_load(void);
void state_save(void);			/* if anything changed */
const char *state_get(const char *what, const char *id);
void state_set(const char *what, const char *id, const char *value);	/* NULL: forget */
void state_touch(const char *list, const char *id);	/* to the front of a list */
int state_rank(const char *list, const char *id);	/* place in a list, or INT_MAX */
const char *state_at(const char *list, int n);
void prefs_load(struct prefs *);
void prefs_save(const struct prefs *);

struct save { char *path; int number, disc; int64_t when; };	/* path without .state */
char *save_folder(const struct game *);
int saves_of(const struct game *, int version, const char *core, struct save **out);	/* newest first */
void saves_free(struct save *, int n);
const char *when_text(const struct save *);

/* ---- draw.c ---- */
typedef uint32_t color;
#define BG 0x14171d
#define BAR 0x0d0f13
#define CARD 0x2a2f39
#define CHOSEN 0x454c5a
#define TEXT 0xf1f3f6
#define DIM 0xb3bac6
#define LIT 0x8ab8ff
#define INK 0x0d1421
#define WHITE 0xffffff
struct image { int w, h; color *px; };
extern color screen[W * H];
void draw_init(void);
void clip(int x, int y, int w, int h);
void unclip(void);
void fill(int x, int y, int w, int h, color c, int alpha);
void box(int x, int y, int w, int h, int radius, color c, int alpha);
void ring(int x, int y, int w, int h, int radius, int thick, color c);	/* drawn just inside */
void picture(const struct image *, int x, int y, int radius, int dim);	/* dim: 0 to 255 towards BG */
int text_width(int size, bool bold, const char *s);
int text(int x, int middle, int size, bool bold, color c, const char *s, int max);	/* cut with dots at max; gives the width */
int paragraph(int x, int y, int w, int size, bool bold, color c, const char *s, int line, int max_lines, bool draw);	/* gives the height */
struct image *load_image(const char *path);
struct image *fit_image(const struct image *, int w, int h);
void free_image(struct image *);
bool save_jpeg(const char *path, const struct image *);
void row(int x, int y, int w, int h, const char *label, const char *value, bool lit);
void fade_edges(int x, int y, int w, int h, bool up, bool down);
struct hint { const char *key, *label; };
void bottom_bar(const struct hint *, int n, int alpha);
void battery(bool alone);

/* ---- device.c ---- */
enum key { K_NONE, K_UP, K_DOWN, K_LEFT, K_RIGHT, K_A, K_B, K_X, K_Y, K_L1, K_R1, K_L2, K_R2, K_SELECT, K_START, K_MENU, K_L3, K_R3, K_QUIT, NKEYS };
void device_open(void);
void device_close(void);		/* give the screen to another program */
bool present(void);			/* show the screen buffer; false if the last picture is still on its way */
enum key next_key(int timeout_ms);	/* presses, with repeats for the arrows */
extern bool held[NKEYS];
extern int16_t stick[4];
int battery_level(void);		/* percent, or -1 */
extern volatile sig_atomic_t quitting;

/* ---- covers.c ---- */
#define TILE 128
const struct image *cover_of(const struct game *);	/* NULL: none yet */
void covers_start(struct library *, const struct prefs *);	/* fetches missing ones in the background */
void covers_stop(void);
bool covers_changed(void);
int fit_cover_main(void);

/* ---- play.c ---- */
struct play_args { const char *core, *rom, *saves, *version, *title, *state; int disc, discs; float shape; };
int play_main(int argc, char **argv);
int play(const struct play_args *);	/* 0, or PLAY_*, or 128 + signal */
enum { PLAY_NO_CORE = 3, PLAY_BAD_GAME = 4 };

int ui_main(void);

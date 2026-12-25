/* The menus. Each screen has a function that draws it and one that handles a button. */
#include "front.h"
#include <errno.h>
#include <pthread.h>
#include <spawn.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

enum scr { HOME, CONSOLE, GAME, PICKER, SWAP, EMU_ASK, MESSAGE, SAVES, DISCS, EMULATOR, STORAGE, SETTINGS, LANGS };
enum { ON_TILES, ON_CONSOLES };				/* parts of HOME */
enum { ON_READY, ON_LETTERS, ON_ARCHIVE, ON_NOTHING };	/* parts of CONSOLE */
struct ui {
	enum scr at;
	int sel, part, con;
	struct game *g;
	int letter;			/* 0: all, else as in struct game */
	int col;			/* the column to come back to after the letters or a short row */
	enum scr from;			/* the list a game was opened from */
	enum scr langs_from;
	int tab; bool show_hidden, asking;
	int swap, emu;			/* version or emulator being asked about */
};
static struct ui u;
static struct library *lib;
static struct prefs prefs;
static struct space space;
static struct running { struct job *j; bool go; char *save; } jobs[8];	/* go: play once done; save: from here */
static int njobs;
static struct job *ending[16];
static int nending;
static struct { char *id; int disc; } notice;
static struct { char title[96], text[320]; struct ui back; } message;
static int scroll_y, scroll_x[2];
static int generation;			/* goes up when what is unpacked changes */

#define COLS 5
#define GAP 10
#define STEP (TILE + GAP)
#define TOP 52
#define BOTTOM (H - 46)

/* ---- small questions about a game ---- */
static const struct console *con_of(const struct game *g) { return &CONSOLES[g->con]; }
static struct running *job_of(const struct game *g)
{
	for (int i = 0; g && i < njobs; i++)
		if (!strcmp(jobs[i].j->id, g->id))
			return &jobs[i];
	return NULL;
}
static int version_named(const struct game *g, const char *name)
{
	for (int i = 0; name && i < g->nversions; i++)
		if (!strcmp(g->v[i].name, name))
			return i;
	return -1;
}
static int chosen(const struct game *g)		/* -1: never chosen */
{
	struct running *r = job_of(g);
	int v = r ? version_named(g, r->j->version) : -1;
	if (v < 0 && g->ready)
		v = g->have_version;
	return v >= 0 ? v : version_named(g, state_get("version", g->id));
}
static int current(const struct game *g)
{
	int v = chosen(g);
	return v >= 0 ? v : best_version(g, &prefs);
}
static int discs_of(const struct game *g) { return g->v[current(g)].ndiscs; }
static int disc_at(const struct game *g)
{
	const char *s = state_get("disc", g->id);
	int n = s ? atoi(s) : 1, max = discs_of(g);
	return n < 1 || n > max ? 1 : n;
}
static void set_disc(const struct game *g, int n) { state_set("disc", g->id, n > 1 ? tmp("%d", n) : NULL); }
static struct entry *entry_of(const struct game *g, int disc) { return &g->v[current(g)].disc[disc - 1]; }
static bool loose(const struct game *g) { return !g->v[current(g)].disc[0].member; }	/* not in an archive */
static bool has_disc(const struct game *g, int n)
{
	if (n < 1 || n > discs_of(g))
		return false;
	return !entry_of(g, n)->member || (g->ready && g->have_version == current(g) && g->have & 1u << n);
}
static int percent(const struct job *j)
{
	int p = j->total > 0 ? atomic_load(&j->done) * 100 / j->total : 0;
	return p > 99 ? 99 : p;
}
static double speed(void)		/* bytes unpacked a second, as measured on this card */
{
	const char *s = state_get("setting", "speed");
	double v = s ? atof(s) : 0;
	return v > 1e5 ? v : 6e6;
}
static double seconds(const struct game *g, int disc) { return entry_of(g, disc)->upto / speed(); }
static const char *wait_text(double s, bool about)
{
	return s < 30 ? about ? "a few seconds" : "Ready in seconds" : tmp(about ? "about %d min" : "About %d min", (int)(s / 60) + 1);
}

/* emulators */
static const struct emulator *emu_at(int con, int n)	/* the nth that is installed */
{
	for (int i = 0; i < 4; i++)
		if (emulator_here(&CONSOLES[con].emus[i]) && n-- == 0)
			return &CONSOLES[con].emus[i];
	return NULL;
}
static int emu_count(int con)
{
	int n = 0;
	while (n < 4 && emu_at(con, n)) n++;
	return n;
}
static int emu_named(int con, const char *core)
{
	const struct emulator *e;
	for (int i = 0; core && (e = emu_at(con, i)); i++)
		if (!strcmp(e->core, core))
			return i;
	return -1;
}
static int default_emu(int con)
{
	int i = emu_named(con, state_get("console-emulator", CONSOLES[con].id));
	return i < 0 ? 0 : i;
}
static int emu_of(const struct game *g)
{
	int i = emu_named(g->con, state_get("emulator", g->id));
	return i < 0 ? default_emu(g->con) : i;
}
static bool console_here(int c) { return lib->count[c] && emu_at(c, 0); }

/* saves that load in the emulator and version chosen now */
static struct save *saves;
static int nsaves, saves_key = -1;
static struct game *saves_for;
static void look_up_saves(struct game *g)
{
	const struct emulator *e = emu_at(g->con, emu_of(g));
	int key = generation * 100000 + current(g) * 10 + emu_of(g);
	if (saves_for == g && saves_key == key)
		return;
	saves_free(saves, nsaves);
	saves = NULL, nsaves = 0;
	if (e && strncmp(e->core, "n64:", 4))
		nsaves = saves_of(g, current(g), e->core, &saves);
	int n = 0;			/* only discs that are still there */
	for (int i = 0; i < nsaves; i++)
		if (saves[i].disc <= discs_of(g))
			saves[n++] = saves[i];
		else
			free(saves[i].path);
	nsaves = n, saves_for = g, saves_key = key;
}
static bool unpacking_disc(const struct game *g, int n) { struct running *r = job_of(g); return r && r->j->disc == n; }
static bool can_continue(struct game *g)
{
	look_up_saves(g);
	return nsaves && (has_disc(g, disc_at(g)) || !unpacking_disc(g, disc_at(g)));
}

/* ---- lists ---- */
static int recent_first(const void *a, const void *b)
{
	const struct game *x = *(struct game *const *)a, *y = *(struct game *const *)b;
	int i = state_rank("recent", x->id), k = state_rank("recent", y->id);
	return i != k ? (i < k ? -1 : 1) : x < y ? -1 : x > y;
}
/* Games of a console, or of all (-1), that can start right now, latest first. */
static int ready_games(int con, struct game **out, int max)
{
	int n = 0;
	for (int i = 0; i < lib->n && n < max; i++) {
		struct game *g = &lib->g[i];
		if ((con >= 0 && g->con != con) || !(g->ready || (con < 0 && loose(g) && state_rank("recent", g->id) != INT_MAX)))
			continue;
		if (console_here(g->con))
			out[n++] = g;
	}
	qsort(out, n, sizeof(*out), recent_first);
	return n;
}
static struct { int con, gen, total, nready, narchive, nshown, letter; struct game **ready, **archive, **shown; unsigned letters; } cut = { .con = -1 };
static int letter_bit(int l) { return l == '#' ? 0 : l - 'A' + 1; }
static void cut_console(void)
{
	if (cut.con != u.con || cut.gen != generation) {
		int n = lib->count[u.con], first = lib->first[u.con];
		uint32_t langs = 0;
		cut.ready = realloc(cut.ready, (n + 1) * sizeof(void *)), cut.archive = realloc(cut.archive, (n + 1) * sizeof(void *)), cut.shown = realloc(cut.shown, (n + 1) * sizeof(void *));
		cut.con = u.con, cut.gen = generation, cut.letters = 0, cut.narchive = cut.total = 0, cut.letter = -1;
		for (int i = 0; i < prefs.nlangs; i++)
			langs |= 1u << prefs.langs[i];
		cut.nready = ready_games(u.con, cut.ready, n);
		for (int i = 0; i < n; i++) {
			struct game *g = &lib->g[first + i];
			if (g->ready)
				continue;
			cut.total++;
			if (langs && !playable_in(g, langs, &prefs))
				continue;
			cut.archive[cut.narchive++] = g;
			cut.letters |= 1u << letter_bit(g->letter);
		}
	}
	if (u.letter && !(cut.letters & 1u << letter_bit(u.letter)))
		u.letter = 0;		/* its last game has just been unpacked */
	if (cut.letter != u.letter) {
		cut.letter = u.letter, cut.nshown = 0;
		for (int i = 0; i < cut.narchive; i++)
			if (!u.letter || cut.archive[i]->letter == u.letter)
				cut.shown[cut.nshown++] = cut.archive[i];
	}
}
static int index_of(struct game **l, int n, const struct game *g)
{
	for (int i = 0; i < n; i++)
		if (l[i] == g)
			return i;
	return -1;
}
/* HOME: what is ready, then the last games that were cleared */
static struct game *tiles[512];
static int ntiles, nghosts;
static void home_tiles(void)
{
	ntiles = ready_games(-1, tiles, 500), nghosts = 0;
	const char *id;
	for (int i = 0; nghosts < 5 && (id = state_at("cleared", i)); i++) {
		struct game *g = find_game(lib, id);
		if (g && !g->ready && console_here(g->con) && index_of(tiles, ntiles, g) < 0)
			tiles[ntiles++] = g, nghosts++;
	}
}
static int consoles[32], nconsoles;
static void home_consoles(void)
{
	nconsoles = 0;
	for (int c = 0; c < NCONSOLES; c++)
		if (console_here(c))
			consoles[nconsoles++] = c;
}
/* STORAGE: being unpacked, then unpacked */
static struct game *stored[1000];
static int nstored;
static void storage_list(void)
{
	static struct game *l[900];
	nstored = 0;
	for (int i = 0; i < njobs; i++) {
		struct game *g = find_game(lib, jobs[i].j->id);
		if (g)
			stored[nstored++] = g;
	}
	int n = 0;
	for (int i = 0; i < lib->n && n < 900; i++)
		if (lib->g[i].ready && !job_of(&lib->g[i]))
			l[n++] = &lib->g[i];
	qsort(l, n, sizeof(*l), recent_first);
	for (int i = 0; i < n; i++)
		stored[nstored++] = l[i];
}

static void refresh(void)		/* after anything was unpacked, removed or saved */
{
	generation++;
	library_ready(lib);
	space_status(&space);
}

/* ---- going places ---- */
static int emu_row(struct game *g) { return 1 + can_continue(g) + (discs_of(g) > 1) + (g->nversions > 1); }
static void land(void)			/* the game's page, on Continue if there is something to continue */
{
	u.at = GAME;
	u.sel = can_continue(u.g) ? 1 : 0;
	scroll_y = 0;
}
static void clear_notice(void) { free(notice.id); notice.id = NULL; }
static void open_game(struct game *g)
{
	u.from = u.at;
	u.g = g, u.con = g->con;
	if (notice.id && !strcmp(notice.id, g->id))
		clear_notice();
	land();
}
static void open_console(int c)
{
	u.at = CONSOLE, u.con = c, u.letter = 0, u.col = 0, u.sel = 0, scroll_y = 0, scroll_x[0] = 0;
	cut_console();
	u.part = cut.nready ? ON_READY : cut.nshown ? ON_ARCHIVE : ON_NOTHING;
}
static void go_home(const struct game *g)
{
	home_tiles(), home_consoles();
	int i = g ? index_of(tiles, ntiles, g) : -1;
	u.at = HOME;
	u.part = i >= 0 ? ON_TILES : ON_CONSOLES;
	u.sel = i >= 0 ? i : 0;
	for (int c = 0; i < 0 && c < nconsoles; c++)
		if (consoles[c] == u.con)
			u.sel = c;
}
static void console_at(const struct game *g)	/* back in the list, on this game if it is still there */
{
	u.at = CONSOLE;
	cut_console();
	int i = index_of(cut.ready, cut.nready, g), k = index_of(cut.shown, cut.nshown, g);
	if (i < 0 && k < 0) {
		int c = u.con, l = u.letter;
		open_console(c);
		u.letter = l;
		cut_console();
		return;
	}
	u.part = i >= 0 ? ON_READY : ON_ARCHIVE;
	u.sel = i >= 0 ? i : k;
}
static void leave_game(void)
{
	if (u.from == HOME)
		go_home(u.g);
	else if (u.from == STORAGE) {
		u.at = STORAGE;
		storage_list();
		int i = index_of(stored, nstored, u.g);
		u.sel = i < 0 ? 0 : i;
	} else
		console_at(u.g);
}
static void say(const char *title, const char *text)
{
	if (u.at != MESSAGE)
		message.back = u;
	snprintf(message.title, sizeof(message.title), "%s", title);
	snprintf(message.text, sizeof(message.text), "%s", text);
	u.at = MESSAGE, u.sel = 0;
}

/* ---- unpacking ---- */
static void forget_job(int i)
{
	free(jobs[i].save);
	memmove(jobs + i, jobs + i + 1, (--njobs - i) * sizeof(*jobs));
}
static void cancel_job(struct game *g)
{
	struct running *r = job_of(g);
	if (!r)
		return;
	atomic_store(&r->j->cancel, true);
	if (nending < 16)
		ending[nending++] = r->j;
	forget_job(r - jobs);
	generation++;
}
static void cleared(const char *id)		/* gone from the cache: a faded tile on HOME */
{
	struct game *g = find_game(lib, id);
	if (g && g->have_version >= 0)
		state_set("version", g->id, g->v[g->have_version].name);
	state_touch("cleared", id);
}
static bool start_job(struct game *g, int version, int disc)
{
	if (g->v[version].ndiscs < disc || !g->v[version].disc[disc - 1].member)
		return false;
	cancel_job(g);
	if (njobs == 8) {
		say("Eight games are unpacking", "Wait for one to finish, or cancel one in Storage.");
		return false;
	}
	struct entry *e = &g->v[version].disc[disc - 1];
	struct job *j = calloc(1, sizeof(*j));
	j->id = strdup(g->id), j->version = strdup(g->v[version].name), j->disc = disc, j->con = g->con;
	j->archive = fmt("%s/%s", GAMES, e->file), j->member = strdup(e->member);
	j->all = e->all, j->size = e->size, j->total = e->upto;
	if (CONSOLES[g->con].discs && !e->all) {
		const char *b = strrchr(e->member, '/');
		j->stem = strdup(b ? b + 1 : e->member);
		*strrchr(j->stem, '.') = 0;
	}
	j->keep = calloc(njobs + 1, sizeof(*j->keep));
	j->keep[j->nkeep++] = strdup(g->id);
	for (int i = 0; i < njobs; i++) {
		int64_t left = jobs[i].j->size * (100 - percent(jobs[i].j)) / 100;
		j->others += left;
		j->keep[j->nkeep++] = strdup(jobs[i].j->id);
	}
	state_set("version", g->id, j->version);
	const char *autoplay = state_get("setting", "auto");
	jobs[njobs++] = (struct running){ j, autoplay && *autoplay == '1', NULL };
	job_start(j);
	generation++;
	return true;
}

static void play_game(struct game *g, int disc, const char *save);
static void check_jobs(void)
{
	for (int i = 0; i < nending; i++)
		if (atomic_load(&ending[i]->state) != JOB_RUNNING) {
			job_free(ending[i]);
			ending[i--] = ending[--nending];
			refresh();
		}
	for (int i = 0; i < njobs; i++) {
		struct job *j = jobs[i].j;
		int s = atomic_load(&j->state);
		if (s == JOB_RUNNING)
			continue;
		struct running r = jobs[i];
		struct game *g = find_game(lib, j->id);
		memmove(jobs + i, jobs + i + 1, (--njobs - i) * sizeof(*jobs));
		i--;
		for (char *line, *rest = j->gone; rest && (line = strsep(&rest, "\n"));)
			if (*line)
				cleared(line);
		refresh();
		if (s == JOB_DONE && j->took > 500 && atomic_load(&j->done) > 4 << 20) {
			double now = atomic_load(&j->done) * 1000.0 / j->took;
			state_set("setting", "speed", tmp("%.0f", state_get("setting", "speed") ? (speed() * 2 + now) / 3 : now));
		}
		if (g && s == JOB_DONE) {
			state_touch("recent", g->id);
			state_set("cleared", g->id, NULL);
			generation++;
			bool here = u.g == g && disc_at(g) == j->disc;
			if (here && u.at == GAME) {
				if (r.go)
					play_game(g, j->disc, r.save);
				else
					land();
			} else if (!(here && u.at == PICKER)) {
				clear_notice();
				notice.id = strdup(g->id), notice.disc = j->disc;
			}
		} else if (g) {
			if (u.g == g && u.at == GAME)
				land();
			say(j->id[0] ? g->title : "", s == JOB_NO_ROOM ? tmp("There is not enough room to unpack it: it needs %s. You can give unpacked games more space in Settings, or free some on the card.", size_text(j->size)) :
				s == JOB_DAMAGED ? "The archive is damaged, or of a kind this handheld cannot read. Copy it to the games drive again." :
				"It could not be written to the card. The card may be full or worn out.");
		}
		state_save();
		free(r.save);
		job_free(j);
	}
}

/* What goes to make room for this disc. The answer is kept until something changes. */
static struct game *going[64];
static int ngoing;
static void look_up_room(struct game *g, int disc)
{
	static struct game *for_game;
	static int for_disc, for_gen = -1, for_version;
	int v = current(g);
	if (for_game == g && for_disc == disc && for_gen == generation && for_version == v)
		return;
	for_game = g, for_disc = disc, for_gen = generation, for_version = v;
	ngoing = 0;
	if (has_disc(g, disc) || unpacking_disc(g, disc))
		return;
	const char *keep[10] = { g->id };
	int n = 1;
	int64_t others = 0;
	for (int i = 0; i < njobs; i++)
		keep[n++] = jobs[i].j->id, others += jobs[i].j->size * (100 - percent(jobs[i].j)) / 100;
	ngoing = makes_way(lib, entry_of(g, disc)->size + others, keep, n, going, 64);
}
static const char *room_text(void)
{
	if (ngoing < 0)
		return "There is no room for this game. You can give unpacked games more space in Settings.";
	if (!ngoing)
		return "";
	return tmp("To make room, %s will go back to the archive. Your saves are kept.", ngoing > 2 ? tmp("%d games you haven’t played much or lately", ngoing) :
		ngoing == 2 ? tmp("%s and %s", going[0]->title, going[1]->title) : going[0]->title);
}

/* ---- playing ---- */
int play(const struct play_args *a)
{
	extern char **environ;
	char disc[16], discs[16], ratio[16];
	snprintf(disc, sizeof(disc), "%d", a->disc), snprintf(discs, sizeof(discs), "%d", a->discs), snprintf(ratio, sizeof(ratio), "%.3f", a->shape);
	char *own[] = { "rg-front", "play", (char *)a->core, (char *)a->rom, (char *)a->saves, (char *)a->version, (char *)a->title, a->state ? (char *)a->state : "", disc, discs, ratio, (char *)ROOT, NULL };
	char *n64[] = { "/opt/n64/n64", (char *)a->core + 4, (char *)a->rom, NULL };
	bool is_n64 = !strncmp(a->core, "n64:", 4);
	pid_t pid;
	int status = 0;
	device_close();
	/* Started through the loader: /proc/self/exe is that, not us */
	int e = is_n64 ? posix_spawn(&pid, n64[0], NULL, NULL, n64, environ) : posix_spawn(&pid, tmp("%s/frontend", ROOT), NULL, NULL, own, environ);
	while (!e && waitpid(pid, &status, 0) < 0 && errno == EINTR)
		if (quitting)
			kill(pid, SIGTERM);
	if (!quitting)
		device_open();
	return e ? PLAY_NO_CORE : WIFSIGNALED(status) ? 128 + WTERMSIG(status) : WEXITSTATUS(status);
}

static void play_game(struct game *g, int disc, const char *save)
{
	const struct emulator *e = emu_at(g->con, emu_of(g));
	int v = current(g);
	char *rom = launch_file(g, v, disc), *folder = save_folder(g);
	if (u.at != GAME && u.g != g)
		u.from = u.at == HOME || u.at == STORAGE ? u.at : CONSOLE, u.con = g->con;
	u.g = g;
	set_disc(g, disc);
	if (notice.id && !strcmp(notice.id, g->id))
		clear_notice();
	state_touch("recent", g->id);
	state_save();
	if (g->ready && !loose(g))
		run((char *[]){ getenv("RG_CACHE") ? getenv("RG_CACHE") : "rg-cache", "played", (char *)g->id, NULL }, NULL);
	covers_stop();
	make_dirs(folder);
	int64_t start = now_ms();
	int r = !rom || !e ? PLAY_BAD_GAME : play(&(struct play_args){ .core = e->core, .rom = rom, .saves = folder, .version = g->v[v].name, .title = g->title,
		.state = save, .disc = disc, .discs = discs_of(g), .shape = con_of(g)->shape });
	free(rom), free(folder);
	if (quitting)
		return;
	refresh();
	land();
	covers_start(lib, &prefs);
	const struct console *c = con_of(g);
	bool bios = c->bios && access(tmp("%s/bios/%s", GAMES, c->bios), F_OK), stopped = r > 128 || (r && now_ms() - start < 5000);
	if (r == PLAY_BAD_GAME || r == PLAY_NO_CORE || (stopped && bios)) {
		say(tmp(stopped && bios ? "%s could not run this game" : "%s could not start this game", e ? e->name : "The handheld"), bios ? tmp("%s games may need the file %s, in the bios folder of the games drive. Without it, some do not start.", c->name, c->bios) :
			emu_count(g->con) > 1 ? "The file may be damaged. Another version or another emulator may work." : "The file may be damaged. Another version may work.");
	} else if (stopped)
		say("The game stopped by itself", tmp("%s gave up. Your saves are kept.%s", e->name, emu_count(g->con) > 1 ? " Another emulator may do better with this game." : ""));
}

static void unpack(void)
{
	struct game *g = u.g;
	bool ask = g->nversions > 1 && prefs.ask && chosen(g) < 0;
	int v = current(g);
	if (!start_job(g, v, disc_at(g)))
		return;
	if (ask) {
		u.at = PICKER, u.asking = true, u.tab = g->v[v].t.kind, u.show_hidden = hidden_by(&g->v[v].t, &prefs), u.sel = v, scroll_y = 0;
	} else
		land();
}
static void remove_game(struct game *g)
{
	cancel_job(g);
	if (g->ready) {
		cleared(g->id);
		if (run((char *[]){ getenv("RG_CACHE") ? getenv("RG_CACHE") : "rg-cache", "drop", (char *)g->id, NULL }, NULL) == 127) {
			char *dir = fmt("%s/cache/%s", GAMES, g->id);
			remove_tree(dir);
			free(dir);
		}
	}
	if (notice.id && !strcmp(notice.id, g->id))
		clear_notice();
	refresh();
}
static void stop_unpacking(struct game *g)
{
	cancel_job(g);
	if (g->ready && !has_disc(g, disc_at(g)))
		for (int n = 1; n < 31; n++)
			if (g->have & 1u << n)
				set_disc(g, n);
}
static void pick_disc(struct game *g, int n)
{
	bool more = (g->ready || job_of(g)) && !has_disc(g, n) && !unpacking_disc(g, n);
	set_disc(g, n);
	if (more)
		start_job(g, current(g), n);
	if (u.at != MESSAGE)
		land();
}
static void choose_version(int v)
{
	struct game *g = u.g;
	int now = current(g);
	bool same = v == now, asking = u.asking;
	u.asking = false;
	if (!same && !asking && g->ready) {
		u.at = SWAP, u.swap = v, u.sel = 0;
		return;
	}
	bool busy = job_of(g) != NULL;
	state_set("version", g->id, g->v[v].name);
	generation++;
	if (!same && (busy || g->ready)) {
		set_disc(g, 1);
		if (g->v[v].disc[0].member)
			start_job(g, v, 1);
		else
			remove_game(g), state_set("version", g->id, g->v[v].name);
	}
	if (u.at != MESSAGE)
		land();
}
static void replace_version(void)
{
	struct game *g = u.g;
	int v = u.swap;
	remove_game(g);
	state_set("cleared", g->id, NULL);
	state_set("version", g->id, g->v[v].name);
	set_disc(g, 1);
	if (g->v[v].disc[0].member)
		start_job(g, v, 1);
	if (u.at != MESSAGE)
		land();
}
static void continue_from(const struct save *s)
{
	struct game *g = u.g;
	char *path = fmt("%s.state", s->path);
	int disc = s->disc;
	if (has_disc(g, disc)) {
		u.at = GAME;
		play_game(g, disc, path);
		free(path);
		return;
	}
	set_disc(g, disc);
	if (unpacking_disc(g, disc) || start_job(g, current(g), disc)) {
		struct running *r = job_of(g);
		free(r->save);
		r->save = path, r->go = true;
		land();
	} else
		free(path);
}

/* ---- drawing ---- */
static void header(const char *title, const char *aside, color c)
{
	int w = aside && *aside ? text_width(18, false, aside) : 0;
	w = w > 440 ? 440 : w;
	text(20, 26, 26, true, TEXT, title, 680 - (w ? w + 20 : 0));
	if (w)
		text(700 - w, 26, 18, false, c, aside, w);
}
static struct game *noticed(void) { return notice.id ? find_game(lib, notice.id) : NULL; }
static const char *news(void)			/* the right side of the header */
{
	struct game *g = noticed();
	if (g)
		return discs_of(g) > 1 ? tmp("%s, disc %d is ready", g->title, notice.disc) : tmp("%s is ready", g->title);
	return !njobs ? "" : njobs > 1 ? tmp("Unpacking %d games", njobs) : tmp("Unpacking %d%%", percent(jobs[0].j));
}
static color news_color(void) { return noticed() ? LIT : DIM; }

static void tile(struct game *g, int x, int y, bool lit, bool ghost)
{
	const struct image *p = cover_of(g);
	struct running *r = job_of(g);
	ghost = ghost && !r;
	int dim = ghost ? lit ? 64 : 128 : 0;
	if (p)
		picture(p, x, y, 8, dim);
	else {
		box(x, y, TILE, TILE, 8, CARD, 255);
		paragraph(x + 10, y + 8, TILE - 18, 18, true, WHITE, g->title, 21, 5, true);
		if (dim)
			box(x, y, TILE, TILE, 8, BG, dim);
	}
	if (r && u.at != GAME) {	/* the page has a bar of its own */
		fill(x, y + TILE - 8, TILE, 8, BG, 255);
		fill(x, y + TILE - 8, TILE * percent(r->j) / 100, 8, WHITE, 255);
	}
	if (lit)
		ring(x - 4, y - 4, TILE + 8, TILE + 8, 12, 4, LIT);
}
static void follow(int *scroll, int start, int size, int view, int total, int before, int after)
{
	if (total <= view) {
		*scroll = 0;
		return;
	}
	if (start - before < *scroll)
		*scroll = start - before;
	if (start + size + after > *scroll + view)
		*scroll = start + size + after - view;
	if (*scroll > total - view)
		*scroll = total - view;
	if (*scroll < 0)
		*scroll = 0;
}

static const char *used_text(void) { return tmp("%s of %s used", size_text(space.used), size_text(space.limit)); }

static void draw_home(void)
{
	const char *n = news();
	home_tiles(), home_consoles();
	if (u.part == ON_TILES && u.sel >= ntiles)
		u.sel = ntiles - 1;
	if (u.part == ON_TILES && !ntiles)
		u.part = ON_CONSOLES, u.sel = 0;
	if (!nconsoles) {
		header("No games yet", n, news_color());
		paragraph(20, 70, 640, 20, false, TEXT, "Connect the handheld to a computer. A drive named RG34GAMES appears there, with a folder in roms for each console, such as roms/snes. "
			"Copy your games into those, zipped or not, then eject the drive.", 28, 8, true);
		bottom_bar((struct hint[]){ { "Y", "Settings" } }, 1, 255);
		return;
	}
	if (ntiles) {
		header("Ready to play", *n ? n : used_text(), news_color());
		if (u.part == ON_TILES)
			follow(&scroll_x[0], u.sel * STEP, TILE, 680, ntiles * STEP - GAP, u.sel ? 36 : 0, u.sel < ntiles - 1 ? 36 : 0);
		clip(0, TOP - 4, W, TILE + 12);
		for (int i = 0; i < ntiles; i++) {
			int x = 20 + i * STEP - scroll_x[0];
			if (x > -TILE && x < W)
				tile(tiles[i], x, TOP + 2, u.part == ON_TILES && u.sel == i, i >= ntiles - nghosts);
		}
		unclip();
		text(20, 211, 26, true, TEXT, "Consoles", 0);
	} else
		header("Consoles", n, news_color());
	int y0 = ntiles ? 236 : TOP + 6, cols = (nconsoles + 1) / 2;
	if (u.part == ON_CONSOLES)
		follow(&scroll_x[1], u.sel / 2 * 170, 160, 680, cols * 170 - GAP, u.sel / 2 ? 20 : 0, u.sel / 2 < cols - 1 ? 20 : 0);
	for (int i = 0; i < nconsoles; i++) {
		int x = 20 + i / 2 * 170 - scroll_x[1], y = y0 + i % 2 * 98;
		bool lit = u.part == ON_CONSOLES && u.sel == i;
		if (x < -160 || x > W)
			continue;
		box(x, y, 160, 88, 8, lit ? LIT : CARD, 255);
		paragraph(x + 10, y + 6, 142, 20, true, lit ? INK : TEXT, CONSOLES[consoles[i]].name, 23, 2, true);
		int c = lib->count[consoles[i]];
		text(x + 10, y + 70, 18, false, lit ? INK : DIM, tmp("%s %s", commas(c), c == 1 ? "game" : "games"), 140);
	}
	struct hint h[] = { { "A", "Open" }, { "X", "Storage" }, { "Y", "Settings" }, { "START", "Play ready game" } };
	bottom_bar(h, noticed() ? 4 : 3, 255);
}

static const char *langs_text(const char *joint)
{
	if (!prefs.nlangs)
		return "All languages";
	if (prefs.nlangs > 2)
		return tmp("%d languages", prefs.nlangs);
	return prefs.nlangs == 1 ? LANG_NAME[prefs.langs[0]] : tmp("%s%s%s", LANG_NAME[prefs.langs[0]], joint, LANG_NAME[prefs.langs[1]]);
}

/* the letters: All, then those that have games */
static int letters[28], nletters;
static void list_letters(void)
{
	nletters = 0;
	letters[nletters++] = 0;
	if (cut.letters & 1)
		letters[nletters++] = '#';
	for (int l = 'A'; l <= 'Z'; l++)
		if (cut.letters & 1u << letter_bit(l))
			letters[nletters++] = l;
}
static int letter_now(void)
{
	list_letters();
	for (int i = 0; i < nletters; i++)
		if (letters[i] == u.letter)
			return i;
	return 0;
}
static void draw_letters(int y)
{
	int at = letter_now(), w[28], total = 0;
	for (int i = 0; i < nletters; i++) {
		w[i] = text_width(18, i == at, i ? (char[]){ letters[i], 0 } : "All") + (i ? 12 : 16);
		w[i] = w[i] < 26 ? 26 : w[i];
		total += w[i];
	}
	int focus = u.part == ON_LETTERS ? u.sel : at, x = 0;
	for (int i = 0; i < focus; i++)
		x += w[i];
	int left = total > 680 ? x - (680 - w[focus]) / 2 : 0;
	left = left > total - 680 ? total - 680 : left;
	left = left < 0 ? 0 : left;
	fill(0, y, W, 38, BG, 255);
	clip(20, y, 680, 38);
	x = 20 - left;
	for (int i = 0; i < nletters; x += w[i++]) {
		bool on = i == at, lit = u.part == ON_LETTERS && u.sel == i;
		const char *s = i ? (char[]){ letters[i], 0 } : "All";
		if (on || lit)
			box(x, y + 2, w[i], 31, 6, lit ? LIT : CHOSEN, 255);
		if (on && lit)
			ring(x, y + 2, w[i], 31, 6, 3, WHITE);
		text(x + (w[i] - text_width(18, on, s)) / 2, y + 18, 18, on, lit ? INK : on ? WHITE : DIM, s, 0);
	}
	for (int i = 0; i < 48; i++) {
		if (left > 0)
			fill(20 + i, y, 1, 38, BG, 255 - i * 5);
		if (left < total - 680)
			fill(699 - i, y, 1, 38, BG, 255 - i * 5);
	}
	unclip();
}

static void draw_console(void)
{
	cut_console();
	int rows_ready = (cut.nready + COLS - 1) / COLS, rows = (cut.nshown + COLS - 1) / COLS, view = BOTTOM - TOP;
	if (u.part == ON_READY && !cut.nready)
		u.part = cut.nshown ? ON_ARCHIVE : ON_NOTHING, u.sel = 0;
	if (u.part == ON_READY && u.sel >= cut.nready)
		u.sel = cut.nready - 1;
	if (u.part == ON_ARCHIVE && u.sel >= cut.nshown)
		u.sel = cut.nshown ? cut.nshown - 1 : 0;
	if (u.part == ON_ARCHIVE && !cut.nshown)
		u.part = cut.nready ? ON_READY : ON_NOTHING, u.sel = 0;
	int ready_y = 29, archive = cut.nready ? ready_y + rows_ready * STEP : 0;
	int strip = archive + 25, grid = strip + 43, total = cut.total ? grid + (rows ? rows * STEP : 60) : archive;
	if (u.part == ON_READY)
		follow(&scroll_y, ready_y + u.sel / COLS * STEP, TILE, view, total, u.sel < COLS ? 999 : 36, 20);
	else if (u.part == ON_ARCHIVE)
		follow(&scroll_y, grid + u.sel / COLS * STEP, TILE, view, total, u.sel < COLS ? 70 : 62, 20);
	else
		follow(&scroll_y, strip, 38, view, total, 30, 60);
	int y = TOP - scroll_y;
	clip(0, TOP, W, view);
	if (cut.nready) {
		text(20, y + 12, 18, true, DIM, "Ready to play", 0);
		for (int i = 0; i < cut.nready; i++) {
			int ty = y + ready_y + i / COLS * STEP;
			if (ty > -TILE && ty < BOTTOM)
				tile(cut.ready[i], 20 + i % COLS * STEP, ty, u.part == ON_READY && u.sel == i, false);
		}
	}
	if (cut.total) {
		int sy = y + strip < TOP ? TOP : y + strip;
		if (!cut.narchive)
			paragraph(20, y + strip + 6, 600, 20, false, TEXT, tmp("None of these games are in %s. Press Y to change languages.", langs_text(" or ")), 27, 3, true);
		for (int i = 0; i < cut.nshown; i++) {
			int ty = y + grid + i / COLS * STEP;
			if (ty > -TILE && ty < BOTTOM)
				tile(cut.shown[i], 20 + i % COLS * STEP, ty, u.part == ON_ARCHIVE && u.sel == i, false);
		}
		fill(0, y + archive, W, 25, BG, 255);
		text(20, y + archive + 12, 18, true, DIM, "In the archive", 0);
		const char *s = prefs.nlangs ? tmp("%s, %s of %s", langs_text(" or "), commas(cut.narchive), commas(cut.total)) : tmp("%s %s", commas(cut.total), cut.total == 1 ? "game" : "games");
		text(700 - text_width(18, false, s), y + archive + 12, 18, false, DIM, s, 0);
		if (cut.narchive) {
			clip(0, TOP, W, view);
			draw_letters(sy);
		}
	}
	unclip();
	fill(0, 0, W, TOP, BG, 255);
	header(CONSOLES[u.con].name, news(), news_color());
	struct hint h[6];
	int n = 0;
	if (u.part == ON_LETTERS)
		h[n++] = (struct hint){ "A", !u.sel ? "Show all" : letters[u.sel] == u.letter ? "Clear" : "Select" };
	else if (u.part != ON_NOTHING)
		h[n++] = (struct hint){ "A", "Open" };
	h[n++] = (struct hint){ "B", "Back" };
	h[n++] = (struct hint){ "Y", "Languages" };
	h[n++] = (struct hint){ "L1 R1", noticed() ? "Console" : "Change console" };
	if (noticed())
		h[n++] = (struct hint){ "START", "Play" };
	bottom_bar(h, n, 255);
}

enum act { A_PLAY, A_NEW, A_CONTINUE, A_DISC, A_VERSION, A_EMULATOR, A_REMOVE, A_UNPACK, A_AUTO, A_CANCEL };
struct action { enum act a; const char *label, *value; };
static int actions(struct game *g, struct action *l)
{
	int n = 0, count = discs_of(g), at = disc_at(g);
	struct running *r = job_of(g);
	bool resume = can_continue(g), here = has_disc(g, at), loading = !here && unpacking_disc(g, at);
	if (here && resume)
		l[n++] = (struct action){ A_NEW, "Start new game", count > 1 ? tmp("Disc %d", at) : "" };
	else if (here)
		l[n++] = (struct action){ A_PLAY, count > 1 ? tmp("Play disc %d", at) : "Play", "" };
	else if (loading)
		l[n++] = (struct action){ A_AUTO, r->save ? "Continue when ready" : "Start when ready", r->go ? "On" : "Off" };
	else {
		const char *s = state_get("setting", "auto");
		l[n++] = (struct action){ A_UNPACK, s && *s == '1' ? "Unpack and play" : "Unpack", wait_text(seconds(g, at), false) };
	}
	if (resume && !loading)
		l[n++] = (struct action){ A_CONTINUE, "Continue", count > 1 ? tmp("Disc %d, %s", saves[0].disc, when_text(&saves[0])) : when_text(&saves[0]) };
	if (count > 1)
		l[n++] = (struct action){ A_DISC, "Disc", tmp("%d of %d", at, count) };
	if (g->nversions > 1)
		l[n++] = (struct action){ A_VERSION, g->ready || r ? "Change version" : "Choose version", tmp("%d available", g->nversions) };
	if (emu_count(g->con) > 1)
		l[n++] = (struct action){ A_EMULATOR, "Emulator", emu_at(g->con, emu_of(g))->name };
	if (loading)
		l[n++] = (struct action){ A_CANCEL, "Cancel unpacking", "" };
	else if (g->ready)
		l[n++] = (struct action){ A_REMOVE, "Remove from storage", size_text(g->held) };
	return n;
}

static void list_rows(int x, int y, int w, int h, int item, int gap, int n)	/* where to scroll for u.sel; rows are drawn by the caller */
{
	(void)x, (void)y, (void)w;
	follow(&scroll_y, u.sel * (item + gap), item, h, n * (item + gap) - gap, u.sel ? 36 : 0, u.sel < n - 1 ? 36 : 0);
}

static void draw_game(void)
{
	struct game *g = u.g;
	struct running *r = job_of(g);
	struct action l[8];
	int n = actions(g, l), y = TOP + 4;
	u.sel = u.sel >= n ? n - 1 : u.sel;
	header(con_of(g)->name, r && !noticed() ? "" : news(), news_color());
	tile(g, 20, y, false, false);
	int th = paragraph(172, y - 2, 528, 28, true, TEXT, g->title, 33, 2, true);
	const struct version *v = &g->v[current(g)];
	const char *s = v->t.label;
	if (v->ndiscs > 1)
		s = tmp("%s, %d discs", s, v->ndiscs);
	if (g->nversions > 1 && chosen(g) < 0)
		s = tmp("%s, best of %d versions", s, g->nversions);
	text(172, y + th + 12, 18, false, DIM, s, 528);
	y += th + 32;
	if (r) {
		double left = (r->j->total - atomic_load(&r->j->done)) / speed();
		const char *t = left < 60 ? "Under a minute" : tmp("About %d min", (int)(left / 60) + 1);
		text(172, y + 11, 20, false, TEXT, discs_of(g) > 1 ? tmp("Unpacking disc %d, %d%%", r->j->disc, percent(r->j)) : tmp("Unpacking, %d%%", percent(r->j)), 0);
		text(700 - text_width(20, false, t), y + 11, 20, false, TEXT, t, 0);
		box(172, y + 28, 528, 12, 6, CARD, 255);
		box(172, y + 28, 12 + 516 * percent(r->j) / 100, 12, 6, LIT, 255);
		y += 50;
	}
	look_up_room(g, disc_at(g));
	const char *room = !r && !has_disc(g, disc_at(g)) ? room_text() : "";
	int rh = *room ? paragraph(172, 0, 528, 18, false, DIM, room, 23, 3, false) + 10 : 0;
	int item = n * 56 - 8 > BOTTOM - 8 - y - rh ? 43 : 48, h = BOTTOM - 6 - y - rh, all = n * (item + 8) - 8;
	list_rows(172, y, 528, h, item, 8, n);
	clip(172, y, 528, h);
	for (int i = 0; i < n; i++)
		row(172, y + i * (item + 8) - scroll_y, 528, item, l[i].label, l[i].value, i == u.sel);
	fade_edges(172, y, 528, h, scroll_y > 0, all > h && scroll_y < all - h);
	unclip();
	if (*room)
		paragraph(172, y + (all < h ? all : h) + 8, 528, 18, false, DIM, room, 23, 3, true);
	bottom_bar((struct hint[]){ { "A", "Select" }, { "B", "Back" }, { "START", "Play ready game" } }, noticed() ? 3 : 2, 255);
}

static const char *const TAB[NKINDS] = { "Releases", "Translations", "Modified", "Problems" };
static bool visible(const struct game *g, int v) { return u.show_hidden || !hidden_by(&g->v[v].t, &prefs); }
static int in_tab(const struct game *g, int tab, int *l)
{
	int n = 0;
	for (int i = 0; i < g->nversions; i++)
		if ((int)g->v[i].t.kind == tab && visible(g, i)) {
			if (l && n < 500)
				l[n] = i;
			n++;
		}
	return n > 500 ? 500 : n;
}
static int nhidden(const struct game *g)
{
	int n = 0;
	for (int i = 0; i < g->nversions; i++)
		n += hidden_by(&g->v[i].t, &prefs);
	return n;
}
static int drift, drift_wait, drift_for = -1;
static void draw_picker(void)
{
	struct game *g = u.g;
	struct running *r = job_of(g);
	static int l[500];
	int x = 20, best = best_version(g, &prefs), hidden = nhidden(g), y = TOP + 62;
	header(g->title, r ? tmp("Unpacking %d%%", percent(r->j)) : g->ready ? "Ready" : loose(g) ? "" : "Not unpacked yet", DIM);
	box(20, TOP, 680, 6, 3, CARD, 255);
	if (g->ready || r)
		box(20, TOP, 6 + 674 * (r ? percent(r->j) : 100) / 100, 6, 3, LIT, 255);
	for (int t = 0; t < NKINDS; t++) {
		int c = in_tab(g, t, NULL);
		if (!c)
			continue;
		const char *s = tmp("%s %d", TAB[t], c);
		int w = text_width(18, false, s) + 24;
		text(x + 12, TOP + 32, 18, false, t == u.tab ? WHITE : DIM, s, 0);
		if (t == u.tab)
			fill(x, TOP + 53, w, 3, LIT, 255);
		x += w + 4;
	}
	int n = in_tab(g, u.tab, l), at = 0, h = BOTTOM - y;
	for (int i = 0; i < n; i++)
		if (l[i] == u.sel)
			at = i;
	bool note = hidden && !u.show_hidden;
	int all = n * 56 - 6 + (note ? 34 : 6);
	follow(&scroll_y, at * 56, 50, h, all, at ? 36 : 0, at < n - 1 ? 36 : 40);
	clip(20, y, 398, h);
	for (int i = 0; i < n; i++) {
		int ry = y + i * 56 - scroll_y;
		bool lit = i == at;
		const struct traits *t = &g->v[l[i]].t;
		const char *badge = (g->ready && !u.asking && l[i] == g->have_version) ? "Unpacked" : l[i] == best ? "Best match" : t->verified ? "Verified" : "";
		if (ry < -50 || ry > H)
			continue;
		box(20, ry, 398, 50, 8, lit ? LIT : CARD, 255);
		int bw = *badge ? text_width(18, false, badge) + 10 : 0, lw = 370 - bw;
		int lines = paragraph(0, 0, lw, 18, false, 0, t->label, 21, 2, false) / 21;
		paragraph(34, ry + 25 - lines * 21 / 2, lw, 18, false, lit ? INK : TEXT, t->label, 21, 2, true);
		if (bw)
			text(404 - bw + 10, ry + 25, 18, false, lit ? INK : DIM, badge, 0);
	}
	if (note)
		text(20, y + n * 56 + 12 - scroll_y, 18, false, DIM, tmp("%d hidden by your version settings", hidden), 398);
	fade_edges(20, y, 398, h, scroll_y > 0, all > h && scroll_y < all - h);
	/* What the tags mean. These cannot be highlighted, so if they do not fit they scroll by themselves. */
	struct note notes[16];
	struct traits t;
	int count;
	read_name(g->v[u.sel].name, &t, notes, 16, &count);
	if (drift_for != u.sel)
		drift_for = u.sel, drift = 0, drift_wait = 20;
	clip(438, y, 262, h);
	int ny = y - drift;
	for (int i = 0; i < count; i++) {
		text(438, ny + 11, 18, true, LIT, notes[i].tag, 262);
		ny += 23 + paragraph(438, ny + 23, 262, 18, false, TEXT, notes[i].text, 23, 6, true) + 10;
	}
	int more = ny + drift - 10 - (y + h);
	if (more > 0 && drift_wait-- <= 0) {
		if (drift >= more)
			drift = 0, drift_wait = 20;
		else if ((drift += 2) >= more)
			drift_wait = 20;
	}
	unclip();
	struct hint hs[] = { { "A", "Use this" }, { "B", "Back" }, { "Y", u.show_hidden ? tmp("Hide %d", hidden) : tmp("Show %d hidden", hidden) } };
	bottom_bar(hs, hidden ? 3 : 2, 255);
}

static void draw_ask(void)
{
	struct game *g = u.g;
	const char *title, *body, *one = "OK", *two = NULL;
	if (u.at == MESSAGE) {
		header("", "", DIM);
		title = message.title, body = message.text;
	} else {
		header(g->title, news(), news_color());
		if (u.at == EMU_ASK) {
			title = tmp("Use %s for every %s game?", emu_at(g->con, u.emu)->name, con_of(g)->name);
			body = "You can keep it to this game, or make it the default. Games with an emulator of their own keep it.";
			one = "Only this game", two = tmp("Every %s game", con_of(g)->name);
		} else {
			const char *now = g->v[current(g)].t.label, *new = g->v[u.swap].t.label;
			int have = __builtin_popcount(g->have);
			title = "Replace the version you have?";
			body = tmp("%s%s will be removed from storage. %s then takes %s to unpack. Your saves are kept.", now,
				have > 1 ? tmp(" and its %d unpacked discs", have) : "", new, wait_text(g->v[u.swap].disc[0].upto / speed(), true));
			one = tmp("Keep %s", now), two = tmp("Replace with %s", new);
		}
	}
	int y = TOP + 12;
	y += paragraph(20, y, 680, 24, true, TEXT, title, 30, 2, true) + 12;
	y += paragraph(20, y, 640, 20, false, TEXT, body, 27, 6, true) + 20;
	row(20, y, 680, 48, one, "", u.sel == 0);
	if (two)
		row(20, y + 56, 680, 48, two, "", u.sel == 1);
	bottom_bar((struct hint[]){ { "A", "Select" }, { "B", "Back" } }, 2, 255);
}

static void draw_saves(void)
{
	struct game *g = u.g;
	static struct image *shot;
	static char *shown;
	look_up_saves(g);
	if (!nsaves) {
		land();
		return;
	}
	u.sel = u.sel >= nsaves ? nsaves - 1 : u.sel;
	const struct save *s = &saves[u.sel];
	bool many = discs_of(g) > 1, missing = !has_disc(g, s->disc), underway = missing && unpacking_disc(g, s->disc);
	int item = many ? 60 : 48, y = TOP + 4, h = BOTTOM - y, all = nsaves * (item + 6) + 4;
	header("Continue", g->title, DIM);
	follow(&scroll_y, u.sel * (item + 6), item, h, all, u.sel ? 36 : 0, u.sel < nsaves - 1 ? 36 : 10);
	clip(20, y, 280, h);
	for (int i = 0; i < nsaves; i++) {
		int ry = y + i * (item + 6) - scroll_y;
		bool lit = i == u.sel;
		if (ry < -item || ry > H)
			continue;
		box(20, ry, 280, item, 8, lit ? LIT : CARD, 255);
		text(34, ry + (many ? 20 : item / 2), 20, false, lit ? INK : TEXT, when_text(&saves[i]), 252);
		if (many)
			text(34, ry + 43, 18, false, lit ? INK : DIM, tmp("Disc %d", saves[i].disc), 252);
	}
	fade_edges(20, y, 280, h, scroll_y > 0, all > h && scroll_y < all - h);
	unclip();
	if (!shown || strcmp(shown, s->path)) {
		free(shown), free_image(shot);
		shown = strdup(s->path);
		char *p = fmt("%s.jpg", s->path);
		shot = load_image(p);
		free(p);
		if (shot && (shot->w > 380 || shot->h > 285)) {
			struct image *q = fit_image(shot, 380, 285);
			free_image(shot);
			shot = q;
		}
	}
	if (shot)
		picture(shot, 320 + (380 - shot->w) / 2, y + (285 - shot->h) / 2, 8, 0);
	else {
		box(320, y, 380, 285, 8, CARD, 255);
		text(340, y + 142, 18, false, DIM, "No picture was kept with this save", 340);
	}
	if (missing) {
		const char *which = many ? tmp("Disc %d", s->disc) : "This game";
		look_up_room(g, s->disc);
		const char *t = underway ? tmp("%s is unpacking, %d%%.", which, percent(job_of(g)->j)) : tmp("%s needs unpacking first, %s.%s%s", which, wait_text(seconds(g, s->disc), true),
			ngoing ? " " : "", ngoing > 0 ? tmp("%s will go back to the archive to make room.", ngoing > 1 ? tmp("%d games you haven’t played lately", ngoing) : going[0]->title) : ngoing ? "There is no room for it." : "");
		paragraph(320, y + 293, 380, 18, false, DIM, t, 22, 4, true);
	}
	bottom_bar((struct hint[]){ { "A", !missing ? "Continue" : underway ? "Continue when ready" : "Unpack and continue" }, { "B", "Back" } }, 2, 255);
}

/* ---- screens that are one list: discs, emulators, storage, settings, languages ---- */
enum { S_LANGS, S_CACHE, S_COVERS, S_REGION, S_REVISION, S_ASK, S_TRANSLATIONS, S_MODIFIED, S_PROBLEMS, NSETTINGS };
static const char *const SETTING[NSETTINGS] = { "Languages I read", "Space for unpacked games", "Download box art over Wi-Fi", "Preferred region", "Preferred revision",
	"Ask which version", "Show fan translations", "Show hacks, cheats and fixes", "Show bad and outdated copies" };
static const char *on_off(int x) { return x ? "On" : "Off"; }
static const char *setting_text(int i)
{
	switch (i) {
	case S_LANGS: return langs_text(", ");
	case S_CACHE: return tmp("%s, 1/%d of the card", size_text(space.limit), space.share);
	case S_COVERS: return on_off(prefs.covers);
	case S_REGION: return REGION_CHOICE[prefs.region];
	case S_REVISION: return prefs.newest ? "Newest" : "Original";
	case S_ASK: return on_off(prefs.ask);
	case S_TRANSLATIONS: return on_off(prefs.translations);
	case S_MODIFIED: return on_off(prefs.modified);
	default: return on_off(prefs.problems);
	}
}
static void change_setting(int i, int by)
{
	/* Preferences never change which version of an unpacked game is used: that is noted with the game */
	switch (i) {
	case S_CACHE: {
		static const int SHARE[] = { 16, 8, 4, 2 };
		int k = 0;
		while (k < 3 && SHARE[k] != space.share) k++;
		char n[8];
		snprintf(n, sizeof(n), "%d", SHARE[(k + by + 4) % 4]);
		run((char *[]){ getenv("RG_CACHE") ? getenv("RG_CACHE") : "rg-cache", "share", n, NULL }, NULL);
		space_status(&space);
		break;
	}
	case S_COVERS:
		prefs.covers ^= 1;
		covers_start(lib, &prefs);
		break;
	case S_REGION: prefs.region = (prefs.region + by + 3) % 3; break;
	case S_REVISION: prefs.newest ^= 1; break;
	case S_ASK: prefs.ask ^= 1; break;
	case S_TRANSLATIONS: prefs.translations ^= 1; break;
	case S_MODIFIED: prefs.modified ^= 1; break;
	case S_PROBLEMS: prefs.problems ^= 1; break;
	}
	prefs_save(&prefs);
	generation++;
}
static int lang_row[NLANGS + 1], lang_count[NLANGS + 1], nlang_rows;	/* row 0: all */
static void count_langs(void)
{
	int n[NLANGS] = { 0 };
	for (int i = 0; i < lib->n; i++)
		for (int l = 0; l < NLANGS; l++)
			n[l] += playable_in(&lib->g[i], 1u << l, &prefs);
	nlang_rows = 0;
	lang_row[nlang_rows] = -1, lang_count[nlang_rows++] = lib->n;
	for (int l = 0; l < NLANGS; l++) {
		bool on = false;
		for (int i = 0; i < prefs.nlangs; i++)
			on |= prefs.langs[i] == l;
		if (n[l] || on)
			lang_row[nlang_rows] = l, lang_count[nlang_rows++] = n[l];
	}
}
static bool lang_on(int l)
{
	for (int i = 0; i < prefs.nlangs; i++)
		if (prefs.langs[i] == l)
			return true;
	return l < 0 && !prefs.nlangs;
}
static void toggle_lang(int l)
{
	int n = 0;
	bool was = lang_on(l);
	if (l < 0)
		prefs.nlangs = 0;
	else if (was) {
		for (int i = 0; i < prefs.nlangs; i++)
			if (prefs.langs[i] != l)
				prefs.langs[n++] = prefs.langs[i];
		prefs.nlangs = n;
	} else
		prefs.langs[prefs.nlangs++] = l;
	u.letter = 0;
	prefs_save(&prefs);
	generation++;
}
static struct ui before_langs;
static void open_langs(void)
{
	before_langs = u;
	u.langs_from = u.at;
	count_langs();
	u.at = LANGS, u.sel = 0, scroll_y = 0;
	for (int i = 0; prefs.nlangs && i < nlang_rows; i++)
		if (lang_row[i] == prefs.langs[0])
			u.sel = i;
}

static void draw_list(void)
{
	struct game *g = u.g;
	struct hint h[4] = { { "A", "Select" }, { "B", "Back" } };
	int n = 0, nh = 2, y0 = TOP;
	const char *title = "", *aside = "", *note = "";
	switch (u.at) {
	case DISCS:
		n = discs_of(g), title = "Choose a disc", aside = g->title;
		look_up_room(g, u.sel + 1);
		note = (g->ready || job_of(g)) && ngoing ? room_text() : "Discs you have unpacked stay, so you can go back to them.";
		break;
	case EMULATOR: n = emu_count(g->con), title = "Emulator", aside = g->title, note = "Save states only load in the emulator that made them."; break;
	case STORAGE:
		storage_list();
		n = nstored, title = "Storage", aside = used_text();
		if (n)
			h[nh++] = (struct hint){ "X", job_of(stored[u.sel < n ? u.sel : n - 1]) ? "Cancel" : "Remove" };
		else
			note = "Nothing is unpacked yet.";
		break;
	case SETTINGS: n = NSETTINGS, title = "Settings", h[0].label = "Change"; break;
	default:
		n = nlang_rows, title = "Languages I read", aside = "For every console";
		h[0].label = u.sel == 0 ? "Show all" : lang_on(lang_row[u.sel]) ? "Clear" : "Select", h[1].label = "Done";
		if (prefs.nlangs)
			h[nh++] = (struct hint){ "X", "Clear all" };
	}
	if (u.sel >= n)
		u.sel = n ? n - 1 : 0;
	header(title, aside, DIM);
	/* Settings have a heading above the first row and the fourth */
	int extra = u.at == SETTINGS ? 27 : 0, all = n * 54 - 6 + extra * 2 + 12 + (*note ? 60 : 0), h0 = BOTTOM - y0;
	int at = u.sel * 54 + extra * (1 + (u.sel >= S_REGION));
	follow(&scroll_y, at, 48, h0, all, u.sel ? 36 : 40, u.sel < n - 1 ? 36 : 80);
	clip(0, y0, W, h0);
	for (int i = 0; i < n; i++) {
		int y = y0 + i * 54 + (u.at == SETTINGS ? extra * (1 + (i >= S_REGION)) : 0) - scroll_y;
		bool lit = i == u.sel;
		if (u.at == SETTINGS && (i == 0 || i == S_REGION))
			text(20, y - 14, 18, true, DIM, i ? "Version settings" : "System", 0);
		if (y < -48 || y > H)
			continue;
		if (u.at == LANGS) {	/* like the letters: grey is chosen, blue is highlighted */
			bool on = lang_on(lang_row[i]);
			const char *c = tmp("%s %s", commas(lang_count[i]), lang_count[i] == 1 ? "game" : "games");
			if (on || lit)
				box(20, y, 680, 48, 8, lit ? LIT : CHOSEN, 255);
			if (on && lit)
				ring(20, y, 680, 48, 8, 3, WHITE);
			color k = lit ? INK : on ? WHITE : DIM;
			text(36, y + 24, 20, on, k, i ? LANG_NAME[lang_row[i]] : "All languages", 0);
			text(684 - text_width(20, on, c), y + 24, 20, on, k, c, 0);
		} else if (u.at == DISCS) {
			struct running *r = job_of(g);
			row(20, y, 680, 48, tmp("Disc %d", i + 1), has_disc(g, i + 1) ? "Unpacked" : unpacking_disc(g, i + 1) ? tmp("Unpacking, %d%%", percent(r->j)) :
				seconds(g, i + 1) < 30 ? "Ready in seconds" : tmp("%s to unpack", wait_text(seconds(g, i + 1), false)), lit);
		} else if (u.at == EMULATOR)
			row(20, y, 680, 48, emu_at(g->con, i)->name, i == default_emu(g->con) ? tmp("Default for %s", con_of(g)->name) : i == emu_of(g) ? "This game" : i ? "" : "Recommended", lit);
		else if (u.at == STORAGE) {
			struct running *r = job_of(stored[i]);
			row(20, y, 680, 48, stored[i]->title, r ? tmp("Unpacking, %d%%", percent(r->j)) : size_text(stored[i]->held), lit);
		} else
			row(20, y, 680, 48, SETTING[i], setting_text(i), lit);
	}
	if (*note)
		paragraph(20, y0 + n * 54 + 4 - scroll_y, 680, 18, false, DIM, note, 23, 2, true);
	fade_edges(0, y0, W, h0, scroll_y > 0, all > h0 && scroll_y < all - h0);
	unclip();
	bottom_bar(h, nh, 255);
}

static void draw(void)
{
	unclip();
	fill(0, 0, W, H, BG, 255);
	switch (u.at) {
	case HOME: draw_home(); break;
	case CONSOLE: draw_console(); break;
	case GAME: draw_game(); break;
	case PICKER: draw_picker(); break;
	case SWAP: case EMU_ASK: case MESSAGE: draw_ask(); break;
	case SAVES: draw_saves(); break;
	default: draw_list();
	}
}

/* ---- buttons ---- */
static void home_key(enum key k)
{
	int x = u.part == ON_TILES ? 84 + u.sel * STEP - scroll_x[0] : 100 + u.sel / 2 * 170 - scroll_x[1];
	switch (k) {
	case K_LEFT:
		if (u.part == ON_TILES) u.sel -= u.sel > 0;
		else if (u.sel > 1) u.sel -= 2;
		break;
	case K_RIGHT:
		if (u.part == ON_TILES) u.sel += u.sel < ntiles - 1;
		else if (u.sel / 2 < (nconsoles - 1) / 2) u.sel = u.sel + 2 < nconsoles ? u.sel + 2 : nconsoles - 1;
		break;
	case K_DOWN:
		if (u.part == ON_TILES) {
			int c = (x - 20 + scroll_x[1]) / 170;
			u.part = ON_CONSOLES, u.sel = c * 2 < nconsoles ? c * 2 : (nconsoles - 1) / 2 * 2;
		} else if (u.sel % 2 == 0 && u.sel + 1 < nconsoles) u.sel++;
		break;
	case K_UP:
		if (u.part == ON_CONSOLES && u.sel % 2) u.sel--;
		else if (u.part == ON_CONSOLES && ntiles) {
			int t = (x - 20 + scroll_x[0]) / STEP;
			u.part = ON_TILES, u.sel = t < 0 ? 0 : t < ntiles ? t : ntiles - 1;
		}
		break;
	case K_A:
		if (u.part == ON_TILES && u.sel < ntiles) open_game(tiles[u.sel]);
		else if (u.part == ON_CONSOLES && u.sel < nconsoles) open_console(consoles[u.sel]);
		break;
	case K_X: space_status(&space); u.at = STORAGE, u.sel = 0, scroll_y = 0; break;
	case K_Y: space_status(&space); u.at = SETTINGS, u.sel = 0, scroll_y = 0; break;
	default: break;
	}
}

static void to_letters(void) { if (cut.narchive) u.part = ON_LETTERS, u.sel = letter_now(); }
static void console_key(enum key k)
{
	cut_console();
	struct game **l = u.part == ON_READY ? cut.ready : cut.shown;
	int n = u.part == ON_READY ? cut.nready : cut.nshown;
	if (k == K_B) {
		go_home(NULL);
		return;
	}
	if (k == K_Y) {
		open_langs();
		return;
	}
	if (k == K_L1 || k == K_R1) {
		home_consoles();
		int i = 0;
		while (i < nconsoles - 1 && consoles[i] != u.con) i++;
		open_console(consoles[(i + (k == K_R1 ? 1 : nconsoles - 1)) % nconsoles]);
		return;
	}
	if (u.part == ON_NOTHING)
		return;
	if (u.part == ON_LETTERS) {
		list_letters();
		if (k == K_LEFT) u.sel -= u.sel > 0;
		if (k == K_RIGHT) u.sel += u.sel < nletters - 1;
		if (k == K_A) {
			u.letter = letters[u.sel] == u.letter ? 0 : letters[u.sel];
			u.col = 0;
			int at = u.letter;
			cut_console();
			u.sel = at || !u.sel ? letter_now() : u.sel;
		}
		if (k == K_UP && cut.nready) {
			int i = (cut.nready - 1) / COLS * COLS + u.col;
			u.part = ON_READY, u.sel = i < cut.nready ? i : cut.nready - 1;
		}
		if (k == K_DOWN && cut.nshown)
			u.part = ON_ARCHIVE, u.sel = u.col < cut.nshown ? u.col : cut.nshown - 1;
		return;
	}
	int r = u.sel / COLS, last = (n - 1) / COLS;
	/* A short row pulls the highlight left; the column to return to is kept */
	int full = r * COLS + u.col < n ? r * COLS + u.col : n - 1;
	if (full != u.sel)
		u.col = u.sel % COLS;
	int page = k == K_L2 || k == K_R2 ? 2 : 1;
	switch (k) {
	case K_LEFT: if (u.sel % COLS) u.col = --u.sel % COLS; break;
	case K_RIGHT: if (u.sel % COLS < COLS - 1 && u.sel < n - 1) u.col = ++u.sel % COLS; break;
	case K_UP: case K_L2:
		if (!r) {
			if (u.part == ON_ARCHIVE) to_letters();
			break;
		}
		r = r - page < 0 ? 0 : r - page;
		u.sel = r * COLS + u.col;
		break;
	case K_DOWN: case K_R2:
		if (r == last) {
			if (u.part == ON_READY) to_letters();
			break;
		}
		r = r + page > last ? last : r + page;
		u.sel = r * COLS + u.col < n ? r * COLS + u.col : n - 1;
		break;
	case K_A: open_game(l[u.sel]); break;
	default: break;
	}
}

static void game_key(enum key k)
{
	struct action l[8];
	struct game *g = u.g;
	int n = actions(g, l);
	if (k == K_UP) u.sel -= u.sel > 0;
	if (k == K_DOWN) u.sel += u.sel < n - 1;
	if (k == K_B) leave_game();
	if (k != K_A)
		return;
	struct running *r = job_of(g);
	switch (l[u.sel].a) {
	case A_PLAY: case A_NEW: play_game(g, disc_at(g), NULL); break;
	case A_CONTINUE: u.at = SAVES, u.sel = 0, scroll_y = 0; break;
	case A_DISC: u.at = DISCS, u.sel = disc_at(g) - 1, scroll_y = 0; break;
	case A_VERSION:
		u.asking = false, u.at = PICKER, u.sel = current(g), u.tab = g->v[u.sel].t.kind, scroll_y = 0;
		u.show_hidden = hidden_by(&g->v[u.sel].t, &prefs);
		break;
	case A_EMULATOR: u.at = EMULATOR, u.sel = emu_of(g), scroll_y = 0; break;
	case A_REMOVE: remove_game(g); land(); break;
	case A_UNPACK: unpack(); break;
	case A_AUTO:
		r->go = !r->go;
		if (!r->save)
			state_set("setting", "auto", r->go ? "1" : "0");
		break;
	case A_CANCEL: stop_unpacking(g); land(); break;
	}
}

static void picker_key(enum key k)
{
	static int l[500];
	int n = in_tab(u.g, u.tab, l), at = 0;
	for (int i = 0; i < n; i++)
		if (l[i] == u.sel)
			at = i;
	if (k == K_UP && at > 0) u.sel = l[at - 1];
	if (k == K_DOWN && at < n - 1) u.sel = l[at + 1];
	if (k == K_LEFT || k == K_RIGHT) {
		int t = u.tab;
		do
			t = (t + (k == K_RIGHT ? 1 : NKINDS - 1)) % NKINDS;
		while (!in_tab(u.g, t, l));
		if (t != u.tab)
			u.tab = t, u.sel = l[0], scroll_y = 0;
	}
	if (k == K_Y && nhidden(u.g)) {
		u.show_hidden = !u.show_hidden;
		if (!visible(u.g, u.sel))
			u.sel = best_version(u.g, &prefs), u.tab = u.g->v[u.sel].t.kind, scroll_y = 0;
		if (!visible(u.g, u.sel))
			u.show_hidden = true;	/* every version is of a hidden kind */
	}
	if (k == K_A) choose_version(u.sel);
	if (k == K_B) u.asking = false, land();
}

static void ask_key(enum key k)
{
	struct game *g = u.g;
	if (k == K_UP) u.sel = 0;
	if (k == K_DOWN && u.at != MESSAGE) u.sel = 1;
	if (u.at == MESSAGE) {
		if (k == K_A || k == K_B)
			u = message.back;
	} else if (u.at == SWAP) {
		if (k == K_B)
			u.at = PICKER, u.sel = u.swap;
		if (k == K_A) {
			if (u.sel) replace_version();
			else land();
		}
	} else {
		if (k == K_B)
			u.at = EMULATOR, u.sel = u.emu;
		if (k == K_A) {
			const char *core = emu_at(g->con, u.emu)->core;
			state_set("emulator", g->id, u.sel ? NULL : core);
			if (u.sel)
				state_set("console-emulator", CONSOLES[g->con].id, core);
			u.at = GAME, u.sel = emu_row(g), scroll_y = 0;
		}
	}
}

static void list_key(enum key k)
{
	struct game *g = u.g;
	int n = u.at == DISCS ? discs_of(g) : u.at == EMULATOR ? emu_count(g->con) : u.at == STORAGE ? nstored : u.at == SETTINGS ? NSETTINGS : u.at == SAVES ? nsaves : nlang_rows;
	if (k == K_UP) u.sel -= u.sel > 0;
	if (k == K_DOWN) u.sel += u.sel < n - 1;
	switch (u.at) {
	case SAVES:
		if (k == K_A) continue_from(&saves[u.sel]);
		if (k == K_B) land();
		break;
	case DISCS:
		if (k == K_A) pick_disc(g, u.sel + 1);
		if (k == K_B) u.at = GAME, u.sel = 1 + can_continue(g), scroll_y = 0;
		break;
	case EMULATOR:
		if (k == K_A && u.sel != emu_of(g)) {
			if (u.sel != default_emu(g->con)) {
				u.emu = u.sel, u.at = EMU_ASK, u.sel = 0;
				break;
			}
			state_set("emulator", g->id, NULL);
		}
		if (k == K_A || k == K_B) u.at = GAME, u.sel = emu_row(g), scroll_y = 0;
		break;
	case STORAGE:
		if (k == K_B) go_home(NULL);
		if (!n) break;
		if (k == K_A) open_game(stored[u.sel]);
		if (k == K_X) {
			if (job_of(stored[u.sel])) stop_unpacking(stored[u.sel]);
			else remove_game(stored[u.sel]);
		}
		break;
	case SETTINGS:
		if (k == K_A && u.sel == S_LANGS) open_langs();
		else if (k == K_A || k == K_RIGHT) change_setting(u.sel, 1);
		else if (k == K_LEFT) change_setting(u.sel, -1);
		if (k == K_B) go_home(NULL);
		break;
	default:
		if (k == K_A) toggle_lang(lang_row[u.sel]);
		if (k == K_X) toggle_lang(-1);
		if (k == K_B) {
			int letter = u.letter;
			u = before_langs;
			scroll_y = 0;
			if (u.at == CONSOLE) {
				/* The same place, unless the new languages have hidden it */
				struct game *was = u.part == ON_READY && u.sel < cut.nready ? cut.ready[u.sel] : u.part == ON_ARCHIVE && u.sel < cut.nshown ? cut.shown[u.sel] : NULL;
				u.letter = prefs.nlangs || letter ? letter : u.letter;
				if (was) console_at(was);
				else open_console(u.con);
			}
		}
	}
}

static void on_key(enum key k)
{
	if (k == K_START && noticed() && (u.at == HOME || u.at == CONSOLE || u.at == GAME || u.at == STORAGE)) {
		struct game *g = noticed();
		int disc = notice.disc;
		if (has_disc(g, disc)) {
			set_disc(g, disc);
			generation++;
			look_up_saves(g);
			char *save = NULL;
			for (int i = 0; i < nsaves && !save; i++)
				if (saves[i].disc == disc)
					save = fmt("%s.state", saves[i].path);
			play_game(g, disc, save);
			free(save);
		}
		return;
	}
	switch (u.at) {
	case HOME: home_key(k); break;
	case CONSOLE: console_key(k); break;
	case GAME: game_key(k); break;
	case PICKER: picker_key(k); break;
	case SWAP: case EMU_ASK: case MESSAGE: ask_key(k); break;
	default: list_key(k);
	}
}

/* ---- the drive, and new games on it ---- */
static _Atomic(struct library *) fresh;
static atomic_int scanning;
static void *scan(void *arg)
{
	(void)arg;
	struct library *l = library_load(true);
	if (l)
		atomic_store(&fresh, l);
	atomic_store(&scanning, 0);
	return NULL;
}
static void start_scan(void)
{
	pthread_t t;
	if (atomic_exchange(&scanning, 1))
		return;
	if (pthread_create(&t, NULL, scan, NULL) == 0)
		pthread_detach(t);
	else
		atomic_store(&scanning, 0);
}
static bool swap_library(void)
{
	struct library *l = atomic_exchange(&fresh, NULL), *old = lib;
	if (!l)
		return false;
	const char *id = u.g ? tmp("%s", u.g->id) : NULL, *back = message.back.g ? tmp("%s", message.back.g->id) : NULL;
	struct game *at = NULL;
	if (u.at == CONSOLE && cut.con == u.con)
		at = u.part == ON_READY && u.sel < cut.nready ? cut.ready[u.sel] : u.part == ON_ARCHIVE && u.sel < cut.nshown ? cut.shown[u.sel] : NULL;
	else if (u.at == HOME && u.part == ON_TILES && u.sel < ntiles)
		at = tiles[u.sel];
	const char *here = at ? tmp("%s", at->id) : NULL;
	lib = l;
	saves_for = NULL, cut.con = -1;
	refresh();
	u.g = find_game(lib, id), message.back.g = find_game(lib, back), before_langs.g = NULL;
	if (u.at == LANGS)
		count_langs();
	else if (u.at == CONSOLE) {
		if (!console_here(u.con)) go_home(NULL);
		else console_at(find_game(lib, here));
	} else if (u.at == HOME && (u.part == ON_TILES || !old->n))
		go_home(find_game(lib, here));
	else if (u.at == MESSAGE ? message.back.at >= GAME && !message.back.g : (u.at == GAME || (u.at > GAME && u.at <= EMULATOR)))
		if (!u.g)
			go_home(NULL);
	if (u.at != HOME && u.at != CONSOLE && u.g && u.at > GAME && u.at <= EMULATOR && u.at != MESSAGE)
		land();			/* version numbers may have shifted */
	library_free(old);
	covers_start(lib, &prefs);
	return true;
}

static void open_drive(void)
{
	for (int c = 0; c < NCONSOLES; c++)
		if (emu_at(c, 0)) {
			char *dir = fmt("%s/roms/%s", GAMES, CONSOLES[c].id);
			make_dirs(dir);
			free(dir);
		}
	char *bios = fmt("%s/bios", GAMES);
	make_dirs(bios);
	free(bios);
	state_load();
	prefs_load(&prefs);
	refresh();
	start_scan();
}

static void draw_away(void)
{
	char *out = NULL;
	run((char *[]){ "rg-games", "state", NULL }, &out);
	bool computer = out && !strncmp(out, "computer", 8);
	free(out);
	unclip();
	fill(0, 0, W, H, BG, 255);
	header(computer ? "Your computer has the games" : "No games drive", "", DIM);
	paragraph(20, 70, 640, 20, false, TEXT, computer ? "You can add games to the roms folder there. Eject the drive on the computer, or unplug the cable, and your games are back here." :
		"The part of the card that holds your games cannot be read. Restarting the handheld may help.", 28, 5, true);
	bottom_bar(NULL, 0, 255);
}

int ui_main(void)
{
	draw_init();
	device_open();
	bool here = drive_here(), dirty = true;
	lib = library_load(false);
	if (here)
		open_drive();
	go_home(NULL);
	if (ntiles)
		u.part = ON_TILES, u.sel = 0;
	covers_start(lib, &prefs);
	int level = battery_level();
	while (!quitting) {
		if (dirty) {
			if (here)
				draw();
			else
				draw_away();
			while (!present() && !quitting)
				usleep(2000);
		}
		bool busy = njobs || nending || atomic_load(&scanning);
		enum key k = next_key(u.at == PICKER ? 100 : busy ? 250 : 1000);
		if (k == K_QUIT)
			break;
		dirty = (here && k != K_NONE) || njobs || u.at == PICKER;
		if (drive_here() != here) {
			here = !here;
			dirty = true;
			if (here) {
				library_free(lib);	/* files may have changed */
				lib = library_load(false);
				u = (struct ui){ .at = HOME };
				message.back.g = NULL;
				saves_for = NULL, cut.con = -1;
				open_drive();
				go_home(NULL);
				covers_start(lib, &prefs);
			}
		}
		if (!here)
			continue;
		if (k)
			on_key(k);
		check_jobs();
		dirty |= swap_library();
		dirty |= covers_changed();
		dirty |= level != battery_level();
		level = battery_level();
		if (u.at != PICKER)
			drift_for = -1;
		state_save();
	}
	for (int i = 0; i < njobs; i++)
		atomic_store(&jobs[i].j->cancel, true);
	state_save();
	device_close();
	return 0;
}

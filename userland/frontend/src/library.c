/* The library: roms/CONSOLE/ on the games drive. An archive is one game with all its versions;
 * loose files with the same title are put together. Archives are read once and remembered. */
#include "front.h"
#include <dirent.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

#define CART(...) .exts = "|" __VA_ARGS__ "|"
const struct console CONSOLES[] = {
	{ "nes", "|nes|fc|famicom|", "NES", CART("nes|unf|unif|fds"), .shape = 4 / 3.f, .covers = "Nintendo_-_Nintendo_Entertainment_System", .emus = { { "FCEUmm", "fceumm" } } },
	{ "snes", "|snes|sfc|", "Super Nintendo", CART("sfc|smc|fig|swc"), .shape = 4 / 3.f, .covers = "Nintendo_-_Super_Nintendo_Entertainment_System", .emus = { { "Snes9x 2010", "snes9x2010" }, { "Snes9x", "snes9x" } } },
	{ "gen", "|gen|genesis|megadrive|md|", "Sega Genesis", CART("md|gen|smd|bin|68k"), .shape = 4 / 3.f, .covers = "Sega_-_Mega_Drive_-_Genesis", .emus = { { "Genesis Plus GX", "genesis_plus_gx" }, { "PicoDrive", "picodrive" } } },
	{ "gb", "|gb|", "Game Boy", CART("gb"), .shape = 10 / 9.f, .covers = "Nintendo_-_Game_Boy", .emus = { { "Gambatte", "gambatte" }, { "mGBA", "mgba" } } },
	{ "gba", "|gba|", "Game Boy Advance", CART("gba|agb"), .shape = 3 / 2.f, .covers = "Nintendo_-_Game_Boy_Advance", .emus = { { "gpSP", "gpsp" }, { "mGBA", "mgba" } } },
	{ "n64", "|n64|", "Nintendo 64", CART("z64|n64|v64"), .shape = 4 / 3.f, .covers = "Nintendo_-_Nintendo_64", .emus = { { "Mupen64Plus GLideN64", "n64:gliden64" }, { "Mupen64Plus Rice", "n64:rice" } } },
	{ "gg", "|gg|gamegear|", "Game Gear", CART("gg"), .shape = 10 / 9.f, .covers = "Sega_-_Game_Gear", .emus = { { "Genesis Plus GX", "genesis_plus_gx" } } },
	{ "psx", "|psx|ps1|playstation|", "PlayStation", .exts = "|cue|chd|pbp|ccd|iso|", .discs = true, .shape = 4 / 3.f, .covers = "Sony_-_PlayStation", .emus = { { "PCSX ReARMed", "pcsx_rearmed" } }, .bios = "scph5501.bin" },
	{ "gbc", "|gbc|", "Game Boy Color", CART("gbc|gb"), .shape = 10 / 9.f, .covers = "Nintendo_-_Game_Boy_Color", .emus = { { "Gambatte", "gambatte" }, { "mGBA", "mgba" } } },
	{ "sms", "|sms|mastersystem|", "Master System", CART("sms"), .shape = 4 / 3.f, .covers = "Sega_-_Master_System_-_Mark_III", .emus = { { "Genesis Plus GX", "genesis_plus_gx" }, { "PicoDrive", "picodrive" } } },
	{ "scd", "|scd|segacd|megacd|", "Sega CD", .exts = "|cue|chd|iso|", .discs = true, .shape = 4 / 3.f, .covers = "Sega_-_Mega-CD_-_Sega_CD", .emus = { { "Genesis Plus GX", "genesis_plus_gx" }, { "PicoDrive", "picodrive" } }, .bios = "bios_CD_U.bin" },
	{ "32x", "|32x|sega32x|", "Sega 32X", CART("32x|bin"), .shape = 4 / 3.f, .covers = "Sega_-_32X", .emus = { { "PicoDrive", "picodrive" } } },
	{ "tg16", "|tg16|pce|pcengine|", "TurboGrafx-16", CART("pce|sgx"), .shape = 4 / 3.f, .covers = "NEC_-_PC_Engine_-_TurboGrafx_16", .emus = { { "Beetle PCE Fast", "mednafen_pce_fast" } } },
	{ "a26", "|a26|atari2600|", "Atari 2600", CART("a26|bin"), .shape = 4 / 3.f, .covers = "Atari_-_2600", .emus = { { "Stella 2014", "stella2014" } } },
	{ "lynx", "|lynx|", "Atari Lynx", CART("lnx|lyx|o"), .shape = 1.57f, .covers = "Atari_-_Lynx", .emus = { { "Handy", "handy" } }, .bios = "lynxboot.img" },
	{ "ngpc", "|ngpc|ngp|", "Neo Geo Pocket Color", CART("ngc|ngp"), .shape = 1.05f, .covers = "SNK_-_Neo_Geo_Pocket_Color", .emus = { { "Beetle NeoPop", "mednafen_ngp" } } },
	{ "ws", "|ws|wonderswan|", "WonderSwan", CART("ws|wsc"), .shape = 1.56f, .covers = "Bandai_-_WonderSwan", .emus = { { "Beetle Cygne", "mednafen_wswan" } } },
	{ "vb", "|vb|virtualboy|", "Virtual Boy", CART("vb|vboy"), .shape = 1.71f, .covers = "Nintendo_-_Virtual_Boy", .emus = { { "Beetle VB", "mednafen_vb" } } },
};
const int NCONSOLES = sizeof(CONSOLES) / sizeof(*CONSOLES);
const char *ROOT = "/opt/frontend";

/* ---- memory that goes all at once ---- */
struct arena { struct arena *next; size_t used, size; char data[]; };
static void *grab(struct arena **a, size_t n)
{
	n = (n + 7) & ~(size_t)7;
	if (!*a || (*a)->used + n > (*a)->size) {
		size_t size = n > 1 << 18 ? n : 1 << 18;
		struct arena *b = malloc(sizeof(*b) + size);
		b->next = *a, b->used = 0, b->size = size;
		*a = b;
	}
	void *p = (*a)->data + (*a)->used;
	(*a)->used += n;
	return memset(p, 0, n);
}
static const char *keep(struct arena **a, const char *s) { return strcpy(grab(a, strlen(s) + 1), s); }

/* ---- what is on the drive: files, and what archives hold ---- */
struct member { char *name; int64_t size, upto; bool all; };
struct found { int con; char *file; int64_t size, mtime; int n; struct member *m; bool archive; };
struct finds { struct found *f; int n; bool changed; };
static char *index_path(void) { return fmt("%s/roms/.library", GAMES); }

static bool has_ext(const char *name, const char *exts)
{
	const char *dot = strrchr(name, '.');
	char want[16];
	return dot && strlen(dot) < 12 && (snprintf(want, sizeof(want), "|%s|", dot + 1), strcasestr(exts, want));
}
static bool is_archive(const char *name) { return has_ext(name, "|zip|7z|rar|"); }
static const char *base(const char *path) { const char *s = strrchr(path, '/'); return s ? s + 1 : path; }
static char *stem(const char *path)
{
	char *s = strdup(base(path)), *dot = strrchr(s, '.');
	if (dot && dot != s)
		*dot = 0;
	return s;
}

static void free_finds(struct finds *l)
{
	for (int i = 0; i < l->n; i++) {
		for (int k = 0; k < l->f[i].n; k++)
			free(l->f[i].m[k].name);
		free(l->f[i].m), free(l->f[i].file);
	}
	free(l->f);
	*l = (struct finds){ 0 };
}
static struct found *add_find(struct finds *l, struct found f)
{
	if ((l->n & 255) == 0)
		l->f = realloc(l->f, (l->n + 256) * sizeof(*l->f));
	l->f[l->n] = f;
	return &l->f[l->n++];
}
static void add_member(struct found *f, char *name, int64_t size, int64_t upto, bool all)
{
	f->m = realloc(f->m, (f->n + 1) * sizeof(*f->m));
	f->m[f->n++] = (struct member){ name, size, upto, all };
}

static void read_index(struct finds *l)
{
	char *path = index_path(), *s = read_file(path, NULL), *rest = s, *line;
	free(path);
	line = strsep(&rest, "\n");
	if (!line || strcmp(line, "library 1")) {
		free(s);
		return;
	}
	while (rest && (line = strsep(&rest, "\n"))) {
		char *k = strsep(&line, "\t"), *a = strsep(&line, "\t"), *b = strsep(&line, "\t"), *c = strsep(&line, "\t");
		if (!line)
			continue;
		if (*k == 'F') {
			int con = 0;
			while (con < NCONSOLES && strcmp(CONSOLES[con].id, a)) con++;
			if (con < NCONSOLES)
				add_find(l, (struct found){ .con = con, .size = atoll(b), .mtime = atoll(c), .file = strdup(line), .archive = is_archive(line) });
		} else if (l->n)
			add_member(&l->f[l->n - 1], strdup(line), atoll(a), atoll(b), *c == '1');
	}
	free(s);
}
static void write_index(const struct finds *l)
{
	size_t len;
	char *s, *path = index_path();
	FILE *f = open_memstream(&s, &len);
	fprintf(f, "library 1\n");
	for (int i = 0; i < l->n; i++) {
		const struct found *x = &l->f[i];
		fprintf(f, "F\t%s\t%lld\t%lld\t%s\n", CONSOLES[x->con].id, (long long)x->size, (long long)x->mtime, x->file);
		for (int k = 0; k < x->n; k++)
			fprintf(f, "M\t%lld\t%lld\t%d\t%s\n", (long long)x->m[k].size, (long long)x->m[k].upto, x->m[k].all, x->m[k].name);
	}
	fclose(f);
	write_file(path, s, len);
	free(s), free(path);
}

/* Which files in an archive are games. A disc is its .cue and every file named like it. */
static void look_inside(struct found *f, const char *path)
{
	struct listing *l;
	bool solid;
	int n = list_archive(path, &l, &solid), starts = 0;
	const struct console *c = &CONSOLES[f->con];
	int64_t before = 0;
	for (int i = 0; i < n; i++)
		starts += has_ext(l[i].name, c->exts) && base(l[i].name)[0] != '.';
	for (int i = 0; i < n; i++) {
		before += l[i].size;
		if (!has_ext(l[i].name, c->exts) || base(l[i].name)[0] == '.' || strpbrk(l[i].name, "\t\n"))
			continue;
		if (!c->discs) {
			add_member(f, strdup(l[i].name), l[i].size, solid ? before : l[i].size, false);
			continue;
		}
		char *st = stem(l[i].name);
		int64_t size = 0, upto = 0, sum = 0;
		for (int k = 0; k < n; k++) {
			sum += l[k].size;
			if (starts == 1 || !strncmp(base(l[k].name), st, strlen(st)))
				size += l[k].size, upto = sum;
		}
		add_member(f, strdup(l[i].name), size, solid ? upto : size, starts == 1);
		free(st);
	}
	for (int i = 0; i < n; i++)
		free(l[i].name);
	if (n >= 0)
		free(l);
}

static int by_file(const void *a, const void *b) { return strcmp(((const struct found *)a)->file, ((const struct found *)b)->file); }

static void walk(struct finds *l, struct finds *old, int con, const char *dir, int depth)
{
	char *path = fmt("%s/%s", GAMES, dir);
	DIR *d = opendir(path);
	struct dirent *e;
	const struct console *c = &CONSOLES[con];
	while (d && (e = readdir(d))) {
		if (e->d_name[0] == '.' || strpbrk(e->d_name, "\t\n"))	/* "._" files from a Mac, too */
			continue;
		char *file = fmt("%s/%s", dir, e->d_name), *full = fmt("%s/%s", GAMES, file);
		struct stat st;
		if (stat(full, &st) == 0 && S_ISDIR(st.st_mode) && depth < 3)
			walk(l, old, con, file, depth + 1);
		else if (S_ISREG(st.st_mode) && (is_archive(file) || has_ext(file, c->exts))) {
			struct found *f = add_find(l, (struct found){ .con = con, .file = strdup(file), .size = st.st_size, .mtime = st.st_mtime, .archive = is_archive(file) });
			struct found *was = old->n ? bsearch(f, old->f, old->n, sizeof(*f), by_file) : NULL;
			if (was && was->con == con && was->size == f->size && was->mtime == f->mtime) {
				f->n = was->n, f->m = was->m;
				was->n = 0, was->m = NULL;
			} else {
				l->changed = true;
				if (f->archive)
					look_inside(f, full);
			}
		}
		free(file), free(full);
	}
	if (d)
		closedir(d);
	free(path);
}

static void scan_drive(struct finds *l)
{
	struct finds old = { 0 };
	read_index(&old);
	if (old.n)
		qsort(old.f, old.n, sizeof(*old.f), by_file);
	char *roms = fmt("%s/roms", GAMES);
	DIR *d = opendir(roms);
	struct dirent *e;
	while (d && (e = readdir(d))) {
		char want[64];
		snprintf(want, sizeof(want), "|%.60s|", e->d_name);
		for (int c = 0; c < NCONSOLES && e->d_name[0] != '.'; c++)
			if (strcasestr(CONSOLES[c].folders, want)) {
				char *dir = fmt("roms/%s", e->d_name);
				walk(l, &old, c, dir, 0);
				free(dir);
			}
	}
	if (d)
		closedir(d);
	l->changed |= l->n != old.n;
	free(roms);
	free_finds(&old);
	if (l->n)
		qsort(l->f, l->n, sizeof(*l->f), by_file);
}

/* ---- from files to games ---- */
struct piece { int con, disc; const char *title, *key, *name; struct entry e; };

/* For folders on FAT32: no : ? * and so on, nor a dot or space at either end */
static void safe(char *s)
{
	for (char *p = s; *p; p++)
		if (strchr("\\/:*?\"<>|", *p) || (unsigned char)*p < 32)
			*p = '_';
	while (*s && strchr(". ", s[strlen(s) - 1]))
		s[strlen(s) - 1] = 0;
	if (*s == '.' || !*s)
		memmove(s + 1, s, strlen(s) + 1), *s = '_';
}

static int by_game(const void *a, const void *b)
{
	const struct piece *x = a, *y = b;
	int r = x->con - y->con;
	if (!r) r = natural(x->key, y->key);
	if (!r) r = strcasecmp(x->key, y->key);
	if (!r) r = strcmp(x->name, y->name);
	return r ? r : x->disc - y->disc;
}

static struct library *build(const struct finds *l)
{
	struct arena *a = NULL;
	struct library *lib = calloc(1, sizeof(*lib));
	struct piece *p = NULL;
	int n = 0, room = 0;
	char title[256], key[256], name[256];
	for (int i = 0; i < l->n; i++) {
		const struct found *f = &l->f[i];
		char *st = stem(f->file);
		read_title(st, title, key, sizeof(title));
		const char *file = keep(&a, f->file), *t = keep(&a, title), *k = keep(&a, key);
		for (int m = 0; m < (f->archive ? f->n : 1); m++) {
			char *own = f->archive ? stem(f->m[m].name) : NULL;
			/* A single file without tags gets those of its archive */
			const char *full = own && (strpbrk(own, "([") || f->n > 1) ? own : st;
			if (n == room)
				p = realloc(p, (room = room * 2 + 1024) * sizeof(*p));
			struct piece *q = &p[n++];
			*q = (struct piece){ .con = f->con, .title = t, .key = k };
			q->disc = disc_of(full, name, sizeof(name) - 1);
			safe(name);
			q->name = keep(&a, name);
			q->e = f->archive ? (struct entry){ file, keep(&a, f->m[m].name), f->m[m].size, f->m[m].upto, f->m[m].all } :
				(struct entry){ .file = file, .size = f->size };
			free(own);
		}
		free(st);
	}
	if (n)
		qsort(p, n, sizeof(*p), by_game);
	lib->g = calloc(n + 1, sizeof(*lib->g));
	for (int i = 0; i < n;) {
		int end = i, nv = 0;
		for (; end < n && p[end].con == p[i].con && !strcasecmp(p[end].key, p[i].key); end++)
			nv += end == i || strcmp(p[end].name, p[end - 1].name);
		struct game *g = &lib->g[lib->n++];
		g->con = p[i].con, g->title = p[i].title, g->key = p[i].key, g->have_version = -1;
		snprintf(name, sizeof(name) - 1, "%s", g->title);
		safe(name);
		g->id = keep(&a, tmp("%s/%s", CONSOLES[g->con].id, name));
		g->folder = strchr(g->id, '/') + 1;
		const char *c = g->key;
		while (*c && !(*c & 0x80) && strchr(" '\"!?.,-+&#*$@", *c)) c++;
		g->letter = (*c >= 'a' && *c <= 'z') ? *c - 32 : (*c >= 'A' && *c <= 'Z') ? *c : '#';
		g->v = grab(&a, nv * sizeof(*g->v));
		while (i < end) {
			int e = i, k = 0;
			while (e < end && !strcmp(p[e].name, p[i].name)) e++;
			struct version *v = &g->v[g->nversions++];
			v->name = p[i].name;
			read_name(v->name, &v->t, NULL, 0, NULL);
			v->disc = grab(&a, (e - i) * sizeof(*v->disc));
			for (int last = -1; i < e; i++)
				if (!k || p[i].disc != last)	/* the same file twice: take the first */
					v->disc[k++] = p[i].e, last = p[i].disc;
			v->ndiscs = k;
		}
		lib->count[g->con]++;
	}
	for (int c = 0, at = 0; c < NCONSOLES; at += lib->count[c++])
		lib->first[c] = at;
	free(p);
	lib->arena = a;
	return lib;
}

/* Runs on a thread of its own when it scans. */
struct library *library_load(bool scan)
{
	struct finds l = { 0 };
	struct library *lib = NULL;
	if (!scan) {
		read_index(&l);
		lib = build(&l);
	} else {
		/* Held open, so that the drive cannot go to a computer halfway: every game would seem gone */
		int fd = open(GAMES, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
		if (fd >= 0 && drive_here()) {
			scan_drive(&l);
			if (l.changed) {
				write_index(&l);
				lib = build(&l);
			}
		}
		if (fd >= 0)
			close(fd);
	}
	free_finds(&l);
	return lib;
}

void library_free(struct library *lib)
{
	if (!lib)
		return;
	for (struct arena *a = lib->arena, *b; a; a = b)
		b = a->next, free(a);
	free(lib->g), free(lib);
}

static int by_id(const void *a, const void *b) { return strcasecmp(*(const char *const *)a, *(const char *const *)b); }
struct game *find_game(struct library *lib, const char *id)
{
	const char *slash = id ? strchr(id, '/') : NULL;
	for (int c = 0; slash && c < NCONSOLES; c++)
		if (strlen(CONSOLES[c].id) == (size_t)(slash - id) && !strncmp(CONSOLES[c].id, id, slash - id))
			for (int i = 0; i < lib->count[c]; i++)
				if (!by_id(&lib->g[lib->first[c] + i].id, &id))
					return &lib->g[lib->first[c] + i];
	return NULL;
}

/* cache/CONSOLE/GAME/ holds a folder per disc, 1 up, and .version with the version's name */
void library_ready(struct library *lib)
{
	for (int i = 0; i < lib->n; i++)
		lib->g[i].ready = false, lib->g[i].have = 0, lib->g[i].held = 0, lib->g[i].have_version = -1;
	for (int c = 0; c < NCONSOLES; c++) {
		char *dir = fmt("%s/cache/%s", GAMES, CONSOLES[c].id);
		DIR *d = lib->count[c] ? opendir(dir) : NULL;
		struct dirent *e;
		while (d && (e = readdir(d))) {
			struct game *g = e->d_name[0] == '.' ? NULL : find_game(lib, tmp("%s/%s", CONSOLES[c].id, e->d_name));
			if (!g)
				continue;
			char *v = fmt("%s/%s/.version", dir, e->d_name), *name = read_file(v, NULL);
			for (int k = 0; name && k < g->nversions; k++)
				if (!strcmp(name, g->v[k].name))
					g->have_version = k;
			free(v), free(name);
			for (int n = 1; g->have_version >= 0 && n <= g->v[g->have_version].ndiscs && n <= 30; n++) {
				char *sub = fmt("%s/%s/%d", dir, e->d_name, n);
				DIR *s = opendir(sub);
				struct dirent *f;
				struct stat st;
				if (s)
					g->have |= 1u << n;
				while (s && (f = readdir(s)))
					if (f->d_name[0] != '.' && fstatat(dirfd(s), f->d_name, &st, 0) == 0)
						g->held += st.st_size;
				if (s)
					closedir(s);
				free(sub);
			}
			g->ready = g->have != 0;
		}
		if (d)
			closedir(d);
		free(dir);
	}
}

char *launch_file(const struct game *g, int version, int disc)
{
	const struct entry *e = &g->v[version].disc[disc - 1];
	if (!e->member)
		return fmt("%s/%s", GAMES, e->file);
	char *dir = fmt("%s/cache/%s/%d", GAMES, g->id, disc), *best = NULL;
	DIR *d = opendir(dir);
	struct dirent *f;
	int rank = 99;
	static const char *const ORDER[] = { "cue", "ccd", "chd", "pbp", "iso" };
	while (d && (f = readdir(d))) {
		int r = 50;
		if (f->d_name[0] == '.' || !has_ext(f->d_name, CONSOLES[g->con].exts))
			continue;
		for (int i = 0; i < 5; i++)
			if (ends_with(f->d_name, ORDER[i]))
				r = i;
		if (r < rank) {
			rank = r;
			free(best);
			best = fmt("%s/%s", dir, f->d_name);
		}
	}
	if (d)
		closedir(d);
	free(dir);
	return best;
}

bool emulator_here(const struct emulator *e)
{
	return e->core && access(!strncmp(e->core, "n64:", 4) ? "/opt/n64/n64" : tmp("%s/cores/%s.so", ROOT, e->core), F_OK) == 0;
}

/* Lowest wins: an official release in the player's language, then a translation into it, then
 * any other release. Region and revision break ties. */
int best_version(const struct game *g, const struct prefs *p)
{
	int best = 0;
	float low[7] = { 0 };
	for (int i = 0; i < g->nversions; i++) {
		const struct traits *t = &g->v[i].t;
		int order = 99;
		for (int l = 0; l < (p->nlangs ? p->nlangs : 1); l++)
			if (t->speaks & 1u << (p->nlangs ? p->langs[l] : ENG)) {
				order = l;
				break;
			}
		float r[7] = { hidden_by(t, p), t->kind == PROBLEM || t->old ? 5 : t->kind == MODIFIED || t->early ? 4 : t->kind == TRANSLATION ? (order < 99 ? 1 : 3) : order < 99 ? 0 : 2,
			order, !strstr(t->region, REGION_CHOICE[p->region]), !t->verified, t->extras, p->newest ? -t->rev : t->rev };
		int k = 0;
		while (i && k < 7 && r[k] == low[k]) k++;
		if (!i || (k < 7 && r[k] < low[k]))
			best = i, memcpy(low, r, sizeof(low));
	}
	return best;
}

/* Demos count only for games that are nothing but demos. */
bool playable_in(const struct game *g, uint32_t langs, const struct prefs *p)
{
	uint32_t full = 0, demos = 0;
	bool any = false;
	for (int i = 0; i < g->nversions; i++) {
		const struct traits *t = &g->v[i].t;
		if (hidden_by(t, p))
			continue;
		if (t->early)
			demos |= t->speaks;
		else
			full |= t->speaks, any = true;
	}
	return (any ? full : demos) & langs;
}

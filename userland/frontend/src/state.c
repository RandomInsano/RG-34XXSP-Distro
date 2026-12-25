/* Choices and history: saves/frontend.txt, lines of WHAT, ID and VALUE with tabs. Lists are in order. */
#include "front.h"
#include <dirent.h>
#include <time.h>
#include <zlib.h>

static struct item { char *what, *id, *value; } *items;
static int nitems;
static bool changed;

static void add(int at, const char *what, const char *id, const char *value)
{
	items = realloc(items, (nitems + 1) * sizeof(*items));
	memmove(items + at + 1, items + at, (nitems++ - at) * sizeof(*items));
	items[at] = (struct item){ strdup(what), strdup(id), strdup(value) };
}
static void drop(int i)
{
	free(items[i].what), free(items[i].id), free(items[i].value);
	memmove(items + i, items + i + 1, (--nitems - i) * sizeof(*items));
}
static int find(const char *what, const char *id)
{
	for (int i = 0; i < nitems; i++)
		if (!strcmp(items[i].id, id) && !strcmp(items[i].what, what))
			return i;
	return -1;
}

void state_load(void)
{
	char *path = fmt("%s/saves/frontend.txt", GAMES), *s = read_file(path, NULL), *line, *rest = s;
	while (nitems)
		drop(0);
	while (rest && (line = strsep(&rest, "\n"))) {
		char *what = strsep(&line, "\t"), *id = strsep(&line, "\t");
		if (id && line)
			add(nitems, what, id, line);
	}
	free(s), free(path);
	changed = false;
}

void state_save(void)
{
	if (!changed || !drive_here())
		return;
	size_t len;
	char *s, *path = fmt("%s/saves/frontend.txt", GAMES);
	FILE *f = open_memstream(&s, &len);
	for (int i = 0; i < nitems; i++)
		fprintf(f, "%s\t%s\t%s\n", items[i].what, items[i].id, items[i].value);
	fclose(f);
	changed = !write_file(path, s, len);
	free(s), free(path);
}

const char *state_get(const char *what, const char *id)
{
	int i = find(what, id);
	return i < 0 ? NULL : items[i].value;
}
void state_set(const char *what, const char *id, const char *value)
{
	int i = find(what, id);
	if (i >= 0 && value && !strcmp(items[i].value, value))
		return;
	changed |= i >= 0 || value;
	char *v = value ? strdup(value) : NULL;	/* it may be the one about to go */
	char *k = strdup(id);
	if (i >= 0)
		drop(i);
	if (v)
		add(nitems, what, k, v);
	free(v), free(k);
}
void state_touch(const char *list, const char *id)
{
	char *k = strdup(id);
	int i = find(list, k);
	if (i >= 0)
		drop(i);
	add(0, list, k, "");
	changed = true;
	free(k);
}
int state_rank(const char *list, const char *id)
{
	int i = find(list, id);
	return i < 0 ? INT_MAX : i;
}
const char *state_at(const char *list, int n)
{
	for (int i = 0; i < nitems; i++)
		if (!strcmp(items[i].what, list) && n-- == 0)
			return items[i].id;
	return NULL;
}

static int number(const char *name, int otherwise)
{
	const char *s = state_get("setting", name);
	return s ? atoi(s) : otherwise;
}
void prefs_load(struct prefs *p)
{
	*p = (struct prefs){ .region = number("region", 0) % 3, .newest = number("newest", 1), .ask = number("ask", 1), .covers = number("covers", 1),
		.translations = number("translations", 1), .modified = number("modified", 1), .problems = number("problems", 0) };
	const char *s = state_get("setting", "languages");
	for (const char *q = s ? s : "0"; *q && p->nlangs < NLANGS; q += strcspn(q, " "), q += *q == ' ') {
		int l = atoi(q);
		if (l >= 0 && l < NLANGS)
			p->langs[p->nlangs++] = l;
	}
}
void prefs_save(const struct prefs *p)
{
	char langs[128] = "";
	for (int i = 0; i < p->nlangs; i++)
		sprintf(langs + strlen(langs), "%s%d", i ? " " : "", p->langs[i]);
	state_set("setting", "languages", langs);
#define KEEP(x) state_set("setting", #x, tmp("%d", p->x))
	KEEP(region); KEEP(newest); KEEP(ask); KEEP(translations); KEEP(modified); KEEP(problems); KEEP(covers);
}

/* saves/CONSOLE/GAME/states/VERSION/NUMBER-dDISC-TIME-CORE.state, with a picture beside it.
 * The number gives the order: the clock cannot be trusted. */
char *save_folder(const struct game *g) { return fmt("%s/saves/%s", GAMES, g->id); }

static int newest_first(const void *a, const void *b) { return ((const struct save *)b)->number - ((const struct save *)a)->number; }

int saves_of(const struct game *g, int version, const char *core, struct save **out)
{
	char *top = save_folder(g), *dir = fmt("%s/states/%s", top, g->v[version].name);
	DIR *d = opendir(dir);
	struct dirent *e;
	int n = 0;
	*out = NULL;
	while (d && (e = readdir(d))) {
		struct save s = { 0 };
		long long when;
		int used = 0;
		size_t len = strlen(e->d_name);
		if (sscanf(e->d_name, "%d-d%d-%lld-%n", &s.number, &s.disc, &when, &used) != 3 || !used || !ends_with(e->d_name, ".state") ||
				len - used - 6 != strlen(core) || strncmp(e->d_name + used, core, strlen(core)))
			continue;
		s.when = when;
		s.path = fmt("%s/%.*s", dir, (int)len - 6, e->d_name);
		*out = realloc(*out, (n + 1) * sizeof(s));
		(*out)[n++] = s;
	}
	if (d)
		closedir(d);
	if (n)
		qsort(*out, n, sizeof(**out), newest_first);
	free(top), free(dir);
	return n;
}
void saves_free(struct save *s, int n)
{
	for (int i = 0; i < n; i++)
		free(s[i].path);
	free(s);
}

const char *when_text(const struct save *s)
{
	time_t now = time(NULL), then = s->when;
	struct tm a, b;
	char clock[16], day[32];
	/* A handheld that has never been online thinks it is 1980 */
	if (then < 1735689600)
		return tmp("Save %d", s->number);
	if (now >= then && now - then < 60)
		return "Just now";
	if (now >= then && now - then < 3600)
		return tmp("%d min ago", (int)((now - then) / 60));
	localtime_r(&then, &a);
	localtime_r(&now, &b);
	strftime(clock, sizeof(clock), "%l:%M %p", &a);
	const char *t = clock + (clock[0] == ' ');
	if (a.tm_year == b.tm_year && a.tm_yday == b.tm_yday)
		return tmp("Today, %s", t);
	now -= 86400;
	localtime_r(&now, &b);
	if (a.tm_year == b.tm_year && a.tm_yday == b.tm_yday)
		return tmp("Yesterday, %s", t);
	strftime(day, sizeof(day), a.tm_year == b.tm_year ? "%B %e" : "%B %e %Y", &a);
	return tmp("%s, %s", day, t);
}

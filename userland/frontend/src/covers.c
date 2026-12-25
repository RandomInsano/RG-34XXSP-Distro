/* Box art: covers/CONSOLE/GAME.jpg on the games drive, exactly one tile in size. Any picture put
 * there is fitted the first time it is shown. Missing ones come from github.com/libretro-thumbnails
 * over Wi-Fi: first the list of names for a console, then the pictures that match our games. */
#include "front.h"
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <spawn.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <stb/stb_image.h>

/* ---- fitting: the whole box, with its own edges stretched into the strips and darkened ---- */
static struct image *fit_box(const struct image *p)
{
	int w = p->w >= p->h ? TILE : p->w * TILE / p->h, h = p->h >= p->w ? TILE : p->h * TILE / p->w;
	w = w < 1 ? 1 : w, h = h < 1 ? 1 : h;
	struct image *s = fit_image(p, w, h), *q = malloc(sizeof(*q));
	*q = (struct image){ TILE, TILE, malloc(TILE * TILE * 4) };
	int x0 = (TILE - w) / 2, y0 = (TILE - h) / 2;
	for (int y = 0; y < TILE; y++)
		for (int x = 0; x < TILE; x++) {
			int sx = x - x0, sy = y - y0;
			bool out = sx < 0 || sy < 0 || sx >= w || sy >= h;
			sx = sx < 0 ? 0 : sx >= w ? w - 1 : sx, sy = sy < 0 ? 0 : sy >= h ? h - 1 : sy;
			color c = s->px[sy * w + sx];
			if (out)
				c = ((c >> 16 & 255) * 14 / 25 + 4) << 16 | ((c >> 8 & 255) * 14 / 25 + 5) << 8 | ((c & 255) * 14 / 25 + 6);
			q->px[y * TILE + x] = c;
		}
	free_image(s);
	return q;
}

/* "rg-front fit-cover": a picture from the internet on standard input, a tile on standard output.
 * A program of its own, and not as root, because the handheld cannot check who sent the picture. */
int fit_cover_main(void)
{
	size_t n = 0, r;
	static unsigned char buf[8 << 20];
	if (getuid() == 0 && (setgid(65534) || setuid(65534)))
		return 1;
	while (n < sizeof(buf) && (r = fread(buf + n, 1, sizeof(buf) - n, stdin)) > 0) n += r;
	int w, h, c;
	if (!stbi_info_from_memory(buf, n, &w, &h, &c) || w < 8 || h < 8 || w > 4096 || h > 4096)
		return 1;
	unsigned char *s = stbi_load_from_memory(buf, n, &w, &h, &c, 3);
	if (!s)
		return 1;
	struct image p = { w, h, malloc((size_t)w * h * 4) };
	for (int i = 0; i < w * h; i++)
		p.px[i] = s[i * 3] << 16 | s[i * 3 + 1] << 8 | s[i * 3 + 2];
	struct image *q = fit_box(&p);
	return fwrite(q->px, 4, TILE * TILE, stdout) == TILE * TILE && fflush(stdout) == 0 ? 0 : 1;
}

/* ---- showing them ---- */
static struct shown { char *id; struct image *p; int64_t used; int miss; } shown[160];
static atomic_int arrived;

const struct image *cover_of(const struct game *g)
{
	struct shown *old = &shown[0];
	int now = atomic_load(&arrived);
	static int64_t clock;
	for (int i = 0; i < 160; i++) {
		if (shown[i].id && !strcmp(shown[i].id, g->id)) {
			shown[i].used = ++clock;
			if (shown[i].p || shown[i].miss == now)
				return shown[i].p;
			old = &shown[i];
			break;
		}
		if (shown[i].used < old->used)
			old = &shown[i];
	}
	free(old->id), free_image(old->p);
	*old = (struct shown){ strdup(g->id), NULL, ++clock, now };
	char *path = fmt("%s/covers/%s.jpg", GAMES, g->id);
	old->p = load_image(path);
	if (!old->p) {
		char *png = fmt("%s/covers/%s.png", GAMES, g->id);
		old->p = load_image(png);
		free(png);
	}
	if (old->p && (old->p->w != TILE || old->p->h != TILE)) {
		struct image *q = fit_box(old->p);
		free_image(old->p);
		old->p = q;
		save_jpeg(path, q);
	}
	free(path);
	return old->p;
}
bool covers_changed(void)
{
	static int seen;
	int now = atomic_load(&arrived);
	return now != seen && (seen = now, true);
}

/* ---- fetching them ---- */
struct want { int con; char *id, *key, *region; };
/* Each start is a batch of its own, which ends and frees itself: waiting for a slow download would freeze the menus */
struct batch { struct want *want; int n, number; atomic_bool stop, over; };
static struct batch *current;

/* Letters and digits only: "Legend of Zelda, The - X" and "The Legend of Zelda: X" become the same */
static void plain(const char *s, size_t len, char *out, size_t size)
{
	char name[256], title[256], key[256];
	size_t n = 0;
	snprintf(name, sizeof(name), "%.*s", (int)len, s);
	read_title(name, title, key, sizeof(key));
	for (const char *p = key; *p && n + 1 < size; p++) {
		if (!strncasecmp(p, " and ", 5)) { p += 3; continue; }
		if (isalnum((unsigned char)*p) || (*p & 0x80))
			out[n++] = tolower((unsigned char)*p);
	}
	out[n] = 0;
}

static bool online(void)
{
	char *s = read_file("/proc/net/route", NULL), *l = s;
	bool yes = getenv("RG_ONLINE") != NULL;
	while (l && (l = strchr(l, '\n')) && *++l) {
		char dev[32];
		unsigned long to = 1;
		if (sscanf(l, "%31s %lx", dev, &to) == 2 && to == 0 && strncmp(dev, "usb", 3))
			yes = true;
	}
	free(s);
	return yes;
}

static bool fetch(const char *url, const char *to)
{
	char *argv[] = { "wget", "-q", "-T", "15", "-O", (char *)to, (char *)url, NULL };
	return run(argv, NULL) == 0;
}

static struct image *fit_apart(const char *file)
{
	extern char **environ;
	int p[2], status = 1;
	pid_t pid;
	char *argv[] = { "rg-front", "fit-cover", NULL };
	if (pipe2(p, O_CLOEXEC))
		return NULL;
	posix_spawn_file_actions_t fa;
	posix_spawn_file_actions_init(&fa);
	posix_spawn_file_actions_addopen(&fa, 0, file, O_RDONLY, 0);
	posix_spawn_file_actions_adddup2(&fa, p[1], 1);
	char *self = fmt("%s/frontend", ROOT);	/* /proc/self/exe is the loader */
	int e = posix_spawn(&pid, self, &fa, NULL, argv, environ);
	free(self);
	posix_spawn_file_actions_destroy(&fa);
	close(p[1]);
	struct image *q = malloc(sizeof(*q));
	*q = (struct image){ TILE, TILE, malloc(TILE * TILE * 4) };
	size_t n = 0;
	ssize_t r;
	while (!e && n < TILE * TILE * 4 && (r = read(p[0], (char *)q->px + n, TILE * TILE * 4 - n)) != 0) {
		if (r < 0 && errno != EINTR)
			break;
		n += r > 0 ? r : 0;
	}
	close(p[0]);
	while (!e && waitpid(pid, &status, 0) < 0 && errno == EINTR) ;
	if (e || status || n < TILE * TILE * 4) {
		free_image(q);
		return NULL;
	}
	return q;
}

static char *escaped(const char *s)
{
	char *out = malloc(strlen(s) * 3 + 1), *p = out;
	for (; *s; s++)
		p += isalnum((unsigned char)*s) || strchr("-_.~", *s) ? (*p = *s, 1) : sprintf(p, "%%%02X", (unsigned char)*s);
	*p = 0;
	return out;
}

/* The answer from GitHub: ... "path": "Name (USA).png", ... */
static char *next_name(char **at)
{
	char *s = strstr(*at, "\"path\":"), *out, *p;
	if (!s || !(s = strchr(s + 7, '"')))
		return NULL;
	out = p = ++s;
	for (; *s && *s != '"'; s++) {
		unsigned u;
		if (*s != '\\') { *p++ = *s; continue; }
		if (*++s == 'u' && sscanf(s + 1, "%4x", &u) == 1) {
			s += 4;
			if (u < 0x80) *p++ = u;
			else if (u < 0x800) *p++ = 0xc0 | u >> 6, *p++ = 0x80 | (u & 63);
			else *p++ = 0xe0 | u >> 12, *p++ = 0x80 | (u >> 6 & 63), *p++ = 0x80 | (u & 63);
		} else if (*s) *p++ = *s;
		else break;
	}
	*at = *s ? s + 1 : s;
	*p = 0;
	return out;
}

struct name { char *key, *file; };
static int by_key(const void *a, const void *b) { return strcmp(((const struct name *)a)->key, ((const struct name *)b)->key); }

static void one_console(struct batch *b, int con)
{
	char *dir = fmt("%s/covers/%s", GAMES, CONSOLES[con].id), *list = fmt("%s/.names", dir), *part = fmt("/tmp/cover.%d.%d", getpid(), b->number);
	struct stat st;
	struct name *names = NULL;
	int n = 0;
	char *s = NULL;
	make_dirs(dir);
	if (stat(list, &st) || st.st_size < 100) {
		char *url = fmt("https://api.github.com/repos/libretro-thumbnails/%s/git/trees/master:Named_Boxarts", CONSOLES[con].covers);
		size_t len;
		if (fetch(url, part) && (s = read_file(part, &len)) && strstr(s, "\"path\""))
			write_file(list, s, len);
		free(s);
		free(url);
	}
	s = read_file(list, NULL);
	for (char *at = s, *name; s && (name = next_name(&at));) {
		char key[256];
		if (!ends_with(name, ".png"))
			continue;
		plain(name, strlen(name) - 4, key, sizeof(key));
		if ((n & 1023) == 0)
			names = realloc(names, (n + 1024) * sizeof(*names));
		names[n++] = (struct name){ strdup(key), name };
	}
	if (n)
		qsort(names, n, sizeof(*names), by_key);
	for (int i = 0; i < b->n && n && !atomic_load(&b->stop); i++) {
		if (b->want[i].con != con)
			continue;
		struct name k = { b->want[i].key, NULL }, *m = bsearch(&k, names, n, sizeof(k), by_key), *best;
		if (!m)
			continue;
		while (m > names && !strcmp(m[-1].key, k.key)) m--;
		best = m;
		int score = -1;
		for (struct name *x = m; x < names + n && !strcmp(x->key, k.key); x++) {
			int is = (b->want[i].region[0] && strstr(x->file, b->want[i].region) ? 4 : 0) + (strstr(x->file, "USA") ? 2 : 0) + !strcasestr(x->file, "(Beta") + !strcasestr(x->file, "(Demo");
			if (is > score)
				score = is, best = x;
		}
		char *file = strdup(best->file);
		for (int hop = 0; hop < 2 && file && !atomic_load(&b->stop); hop++) {
			char *esc = escaped(file), *url = fmt("https://raw.githubusercontent.com/libretro-thumbnails/%s/master/Named_Boxarts/%s", CONSOLES[con].covers, esc);
			free(file), free(esc);
			file = NULL;
			if (fetch(url, part) && drive_here()) {
				size_t len = 0;
				struct image *p = fit_apart(part);
				if (p) {
					char *to = fmt("%s/covers/%s.jpg", GAMES, b->want[i].id);
					if (save_jpeg(to, p))
						atomic_fetch_add(&arrived, 1);
					free(to), free_image(p);
				} else if (stat(part, &st) == 0 && st.st_size < 250 && (file = read_file(part, &len)) && (!ends_with(file, ".png") || strchr(file, '/')))
					free(file), file = NULL;	/* else: the name of the same picture elsewhere */
			}
			free(url);
		}
		free(file);
	}
	unlink(part);
	for (int i = 0; i < n; i++)
		free(names[i].key);
	free(names), free(s), free(dir), free(list), free(part);
}

static void free_batch(struct batch *b)
{
	for (int i = 0; i < b->n; i++)
		free(b->want[i].id), free(b->want[i].key), free(b->want[i].region);
	free(b->want);
	atomic_store(&b->over, true);	/* covers_stop frees the rest */
}

static void *work(void *arg)
{
	struct batch *b = arg;
	for (int c = 0; c < NCONSOLES && !atomic_load(&b->stop); c++) {
		bool any = false;
		for (int i = 0; i < b->n && !any; i++)
			any = b->want[i].con == c;
		while (any && !atomic_load(&b->stop) && !online())
			for (int i = 0; i < 100 && !atomic_load(&b->stop); i++)
				usleep(100000);
		/* Held for one console at a time, so that a computer can still get the drive in between */
		int fd = any && !atomic_load(&b->stop) ? open(GAMES, O_RDONLY | O_DIRECTORY | O_CLOEXEC) : -1;
		if (fd >= 0 && drive_here())
			one_console(b, c);
		if (fd >= 0)
			close(fd);
	}
	free_batch(b);
	return NULL;
}

void covers_start(struct library *lib, const struct prefs *p)
{
	static int number;
	covers_stop();
	if (!p->covers || (getenv("RG_SHOTS") && !getenv("RG_ONLINE")))
		return;
	struct batch *b = calloc(1, sizeof(*b));
	b->number = ++number;
	for (int pass = 0; pass < 2; pass++)	/* games that are unpacked come first */
		for (int i = 0; i < lib->n; i++) {
			struct game *g = &lib->g[i];
			char *path = fmt("%s/covers/%s.jpg", GAMES, g->id), key[256];
			bool skip = g->ready != !pass || access(path, F_OK) == 0;
			free(path);
			if (skip)
				continue;
			plain(g->title, strlen(g->title), key, sizeof(key));
			if ((b->n & 255) == 0)
				b->want = realloc(b->want, (b->n + 256) * sizeof(*b->want));
			b->want[b->n++] = (struct want){ g->con, strdup(g->id), strdup(key), strdup(g->v[best_version(g, p)].t.region) };
		}
	pthread_t t;
	if (b->n && pthread_create(&t, NULL, work, b) == 0) {
		pthread_detach(t);
		current = b;
	} else {
		free_batch(b);
		free(b);
	}
}
void covers_stop(void)
{
	static struct batch *old[64];
	static int nold;
	if (current && nold < 64)
		old[nold++] = current;
	if (current)
		atomic_store(&current->stop, true);
	current = NULL;
	for (int i = 0; i < nold; i++)
		if (atomic_load(&old[i]->over))
			free(old[i]), old[i--] = old[--nold];
}

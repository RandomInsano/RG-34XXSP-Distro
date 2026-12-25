/* Unpacking: reads an archive on a thread of its own, into cache/.new, then moves the finished
 * disc into place, so that a game that is there is always whole. */
#include "front.h"
#include <archive.h>
#include <archive_entry.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/syscall.h>
#include <unistd.h>

static struct archive *open_archive(const char *path)
{
	struct archive *a = archive_read_new();
	archive_read_support_format_zip(a);
	archive_read_support_format_7zip(a);
	archive_read_support_format_rar(a);
	archive_read_support_format_rar5(a);
	if (archive_read_open_filename(a, path, 1 << 18) == ARCHIVE_OK)
		return a;
	archive_read_free(a);
	return NULL;
}
static const char *name_of(struct archive_entry *e)
{
	const char *s = archive_entry_pathname_utf8(e);
	return s ? s : archive_entry_pathname(e);
}

int list_archive(const char *path, struct listing **out, bool *solid)
{
	struct archive *a = open_archive(path);
	struct archive_entry *e;
	struct listing *l = NULL;
	int n = 0, r;
	if (!a)
		return -1;
	while ((r = archive_read_next_header(a, &e)) == ARCHIVE_OK || r == ARCHIVE_WARN) {
		const char *name = name_of(e);
		if (!name || archive_entry_filetype(e) != AE_IFREG)
			continue;
		if ((n & 63) == 0)
			l = realloc(l, (n + 64) * sizeof(*l));
		l[n++] = (struct listing){ strdup(name), archive_entry_size(e) };
	}
	*solid = (archive_format(a) & ARCHIVE_FORMAT_BASE_MASK) != ARCHIVE_FORMAT_ZIP;
	archive_read_free(a);
	*out = l;
	return n;
}

static int extract(struct job *j, const char *dir)
{
	struct archive *a = open_archive(j->archive);
	struct archive_entry *e;
	int r = ARCHIVE_EOF, result = JOB_DAMAGED, files = 0, fd = -1;
	int64_t got = 0;
	if (!a)
		return JOB_DAMAGED;
	bool zip = false;
	static const int CHUNK = 1 << 18;
	char *buf = malloc(CHUNK);
	while ((r = archive_read_next_header(a, &e)) == ARCHIVE_OK || r == ARCHIVE_WARN) {
		const char *name = name_of(e);
		if (!name || archive_entry_filetype(e) != AE_IFREG)
			continue;
		zip = (archive_format(a) & ARCHIVE_FORMAT_BASE_MASK) == ARCHIVE_FORMAT_ZIP;
		const char *own = strrchr(name, '/') ? strrchr(name, '/') + 1 : name;	/* never outside our folder */
		bool want = j->all || (j->stem ? !strncmp(own, j->stem, strlen(j->stem)) : !strcmp(name, j->member));
		if (!want && zip)
			continue;
		if (want) {
			char *safe = strdup(own), *path;
			for (char *p = safe; *p; p++)
				if (strchr("\\:*?\"<>|", *p))
					*p = '_';
			path = fmt("%s/%s", dir, safe);
			fd = *safe && *safe != '.' ? open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644) : -1;
			free(path), free(safe);
			if (fd < 0) {
				if (*own == '.')
					continue;
				result = JOB_WRITE;
				goto out;
			}
		}
		/* In a solid archive everything before the game has to be read as well */
		ssize_t n;
		int64_t size = 0, expect = archive_entry_size_is_set(e) ? archive_entry_size(e) : -1;
		while ((n = archive_read_data(a, buf, CHUNK)) > 0) {
			if (atomic_load(&j->cancel)) {
				result = JOB_CANCELLED;
				goto out;
			}
			for (ssize_t w = 0, k; want && w < n; w += k)
				if ((k = write(fd, buf + w, n - w)) < 0) {
					if (errno == EINTR) { k = 0; continue; }
					result = JOB_WRITE;
					goto out;
				}
			size += n;
			atomic_fetch_add(&j->done, n);
		}
		if (want) {
			if (n < 0 || (expect >= 0 && size != expect))
				goto out;
			int bad = fsync(fd);
			bad |= close(fd);
			fd = -1;
			if (bad) {
				result = JOB_WRITE;
				goto out;
			}
			files++;
			got += size;
			if (!j->all && !j->stem)
				break;
		}
	}
	if (files && got >= j->size)
		result = JOB_DONE;
out:
	if (fd >= 0)
		close(fd);
	free(buf);
	archive_read_free(a);
	return result;
}

static bool sync_dir(const char *path)
{
	int fd = open(path, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
	bool ok = fd >= 0 && syncfs(fd) == 0;
	if (fd >= 0)
		close(fd);
	return ok;
}

/* ---- space: rg-cache keeps the limit and picks what goes ---- */
static const char *tool(void) { const char *s = getenv("RG_CACHE"); return s ? s : "rg-cache"; }

bool space_status(struct space *s)
{
	char *out, *argv[] = { (char *)tool(), "status", NULL }, *share[] = { (char *)tool(), "share", NULL };
	*s = (struct space){ .share = 8 };
	int r = run(argv, &out);
	if (r == 0) {
		for (char *l = out; l && *l; l = strchr(l, '\n') ? strchr(l, '\n') + 1 : NULL)
			if (sscanf(l, "limit %lld", (long long *)&s->limit) || sscanf(l, "used %lld", (long long *)&s->used))
				;
			else
				sscanf(l, "free %lld", (long long *)&s->free);
	}
	free(out);
	if (r == 0 && run(share, &out) == 0)
		s->share = atoi(out), free(out);
	if (r == 0)
		return true;
	/* An image without rg-cache: use what is free, clear nothing */
	struct statvfs v;
	if (statvfs(GAMES, &v))
		return false;
	s->free = (int64_t)v.f_bavail * v.f_frsize;
	s->limit = s->free;
	return true;
}

static bool make_room(struct job *j)
{
	char bytes[32];
	char **argv = calloc(j->nkeep + 4, sizeof(*argv));
	snprintf(bytes, sizeof(bytes), "%lld", (long long)(j->size + j->others));
	argv[0] = (char *)tool(), argv[1] = "room", argv[2] = bytes;
	memcpy(argv + 3, j->keep, j->nkeep * sizeof(*argv));
	int r = run(argv, &j->gone);
	free(argv);
	struct statvfs v;
	if (r == 127)
		return statvfs(GAMES, &v) == 0 && (int64_t)v.f_bavail * v.f_frsize > j->size + j->others + (64ll << 20);
	return r == 0;
}

/* The games "rg-cache room" would remove, for the notice before unpacking. Keep in step with rg-cache:
 * played once, oldest first, while those hold more than p; then favourites. */
int makes_way(struct library *lib, int64_t need, const char *const *keep, int nkeep, struct game **out, int max)
{
	struct space s;
	char *path = fmt("%s/cache/.plays", GAMES), *text = read_file(path, NULL), *rest = text, *line;
	struct { struct game *g; int list; bool out; } l[512];
	int n = 0, r = 0;
	int64_t p = -1, once = 0;
	free(path);
	if (!space_status(&s)) {
		free(text);
		return 0;
	}
	while (rest && (line = strsep(&rest, "\n")) && n < 512) {
		char *k = strsep(&line, "\t"), *a = strsep(&line, "\t");
		if (*k == 'p' && a)
			p = atoll(a) * 1024;
		if (*k != 't' || !line)
			continue;
		strsep(&line, "\t");
		struct game *g = line ? find_game(lib, line) : NULL;
		if (g && g->ready)
			l[n].g = g, l[n].out = false, l[n++].list = k[1] - '0';
	}
	free(text);
	for (int i = 0; i < lib->n && n < 512; i++) {	/* unpacked, never played: like played once, and new */
		bool known = !lib->g[i].ready;
		for (int k = 0; k < n && !known; k++)
			known = l[k].g == &lib->g[i];
		if (!known)
			l[n].g = &lib->g[i], l[n].out = false, l[n++].list = 1;
	}
	if (p < 0)
		p = s.limit / 4;
	for (int i = 0; i < n; i++)
		once += l[i].list == 1 ? l[i].g->held : 0;
	need += 1 << 20;
	int64_t over = s.used + need - s.limit, tight = need + (64 << 20) - s.free;
	over = tight > over ? tight : over;
	while (over > 0) {
		int pick = -1;
		for (int pass = 0; pass < 2 && pick < 0; pass++)
			for (int i = 0; i < n && pick < 0; i++) {
				bool kept = l[i].out || l[i].list != ((once > p) == !pass ? 1 : 2);
				for (int k = 0; k < nkeep && !kept; k++)
					kept = !strcmp(keep[k], l[i].g->id);
				if (!kept)
					pick = i;
			}
		if (pick < 0)
			return -1;	/* it cannot fit */
		l[pick].out = true;
		over -= l[pick].g->held;
		once -= l[pick].list == 1 ? l[pick].g->held : 0;
		if (r < max)
			out[r] = l[pick].g;
		r++;
	}
	return r;
}

static void *work(void *arg)
{
	struct job *j = arg;
	int64_t start = now_ms();
	int result = JOB_WRITE;
	setpriority(PRIO_PROCESS, syscall(SYS_gettid), 15);	/* a game may be running */
	int hold = open(GAMES, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
	char *top = fmt("%s/cache/.new/%d", GAMES, j->number), *disc = fmt("%s/%d", top, j->disc), *game = fmt("%s/cache/%s", GAMES, j->id);
	char *mark = fmt("%s/.version", top), *old = fmt("%s/.version", game), *have = read_file(old, NULL);
	static pthread_mutex_t space = PTHREAD_MUTEX_INITIALIZER;
	if (hold < 0 || !drive_here())
		goto out;
	remove_tree(top);
	pthread_mutex_lock(&space);
	bool fits = make_room(j);
	pthread_mutex_unlock(&space);
	if (!fits) {
		result = JOB_NO_ROOM;
		goto out;
	}
	if (make_dirs(disc))
		goto out;
	result = extract(j, disc);
	if (result != JOB_DONE)
		goto out;
	result = JOB_WRITE;
	bool added = have && !strcmp(have, j->version);
	if (added) {	/* another disc for a game that is there */
		char *to = fmt("%s/%d", game, j->disc);
		if (!sync_dir(top))
			goto out;
		remove_tree(to);
		if (rename(disc, to) == 0)
			result = JOB_DONE;
		free(to);
	} else {
		if (!write_file(mark, j->version, strlen(j->version)) || !sync_dir(top))
			goto out;
		remove_tree(game);
		char *con = strdup(game);
		*strrchr(con, '/') = 0;
		make_dirs(con);
		free(con);
		if (rename(top, game) == 0)
			result = JOB_DONE;
	}
	sync_dir(GAMES);
out:
	remove_tree(top);
	free(top), free(disc), free(game), free(mark), free(old), free(have);
	if (hold >= 0)
		close(hold);
	j->took = now_ms() - start;
	atomic_store(&j->state, result);
	return NULL;
}

void job_start(struct job *j)
{
	static int number;
	pthread_t t;
	pthread_attr_t a;
	j->number = ++number;
	j->started = now_ms();
	pthread_attr_init(&a);
	pthread_attr_setdetachstate(&a, PTHREAD_CREATE_DETACHED);
	if (pthread_create(&t, &a, work, j))
		atomic_store(&j->state, JOB_WRITE);
	pthread_attr_destroy(&a);
}
void job_free(struct job *j)
{
	for (int i = 0; i < j->nkeep; i++)
		free(j->keep[i]);
	free(j->keep), free(j->id), free(j->version), free(j->archive), free(j->member), free(j->stem), free(j->gone), free(j);
}

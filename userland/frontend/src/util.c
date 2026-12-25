#include "front.h"
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdarg.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

const char *GAMES = "/games";
extern char **environ;

char *fmt(const char *f, ...)
{
	va_list a;
	char *s;
	va_start(a, f);
	if (vasprintf(&s, f, a) < 0)
		abort();
	va_end(a);
	return s;
}

const char *tmp(const char *f, ...)
{
	static char buf[32][512];
	static int i;
	va_list a;
	char *s = buf[i++ % 32];
	va_start(a, f);
	vsnprintf(s, sizeof(buf[0]), f, a);
	va_end(a);
	return s;
}

const char *commas(long n)
{
	return n < 1000 ? tmp("%ld", n) : n < 1000000 ? tmp("%ld,%03ld", n / 1000, n % 1000) :
		tmp("%ld,%03ld,%03ld", n / 1000000, n / 1000 % 1000, n % 1000);
}

const char *size_text(int64_t bytes)
{
	double mb = bytes / 1e6;
	if (mb < 1)
		return tmp("%d KB", (int)(bytes / 1000) + 1);
	if (mb < 1000)
		return tmp("%.0f MB", mb);
	return mb >= 10000 ? tmp("%.0f GB", mb / 1000) : tmp("%.1f GB", mb / 1000);
}

char *read_file(const char *path, size_t *len)
{
	FILE *f = fopen(path, "re");
	struct stat st;
	char *s = NULL;
	if (!f)
		return NULL;
	if (fstat(fileno(f), &st) == 0 && S_ISREG(st.st_mode)) {
		size_t n = 0, r, room = st.st_size + 4096;	/* files in /proc say 0 */
		s = malloc(room + 1);
		while (s && (r = fread(s + n, 1, room - n, f)) > 0)
			if ((n += r) == room)
				s = realloc(s, (room *= 2) + 1);
		if (s)
			s[n] = 0;
		if (len)
			*len = n;
	}
	fclose(f);
	return s;
}

bool write_file(const char *path, const void *data, size_t len)
{
	char *part = fmt("%s.part", path);
	int fd = open(part, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644);
	bool ok = fd >= 0;
	for (size_t n = 0; ok && n < len;) {
		ssize_t w = write(fd, (const char *)data + n, len - n);
		if (w < 0 && errno == EINTR)
			continue;
		ok = w > 0;
		n += ok ? w : 0;
	}
	if (fd >= 0) {
		ok = fsync(fd) == 0 && ok;
		ok = close(fd) == 0 && ok;
	}
	ok = ok && rename(part, path) == 0;
	if (!ok)
		unlink(part);
	free(part);
	return ok;
}

int make_dirs(const char *path)
{
	char p[PATH_MAX];
	snprintf(p, sizeof(p), "%s", path);
	for (char *s = p + 1; *s; s++)
		if (*s == '/') {
			*s = 0;
			mkdir(p, 0755);
			*s = '/';
		}
	return mkdir(p, 0755) == 0 || errno == EEXIST ? 0 : -1;
}

int run(char *const argv[], char **out)
{
	int p[2] = { -1, -1 }, status;
	pid_t pid;
	posix_spawn_file_actions_t fa;
	posix_spawn_file_actions_init(&fa);
	posix_spawn_file_actions_addopen(&fa, 0, "/dev/null", O_RDONLY, 0);
	if (out) {
		*out = NULL;
		if (pipe2(p, O_CLOEXEC))
			return 127;
		posix_spawn_file_actions_adddup2(&fa, p[1], 1);
	}
	int e = posix_spawnp(&pid, argv[0], &fa, NULL, argv, environ);
	posix_spawn_file_actions_destroy(&fa);
	if (out) {
		close(p[1]);
		size_t n = 0, room = 0;
		ssize_t r = 0;
		char *s = NULL;
		do {
			n += r;
			if (room < n + 4097)
				s = realloc(s, room = room * 2 + 8192);
			r = e ? 0 : read(p[0], s + n, 4096);
		} while (r > 0 || (r < 0 && errno == EINTR && (r = 0, 1)));
		s[n] = 0;
		*out = s;
		close(p[0]);
	}
	if (e)
		return 127;
	while (waitpid(pid, &status, 0) < 0)
		if (errno != EINTR)
			return 127;
	return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}

void remove_tree(const char *path)
{
	DIR *d = opendir(path);
	struct dirent *e;
	while (d && (e = readdir(d))) {
		if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, ".."))
			continue;
		char *p = fmt("%s/%s", path, e->d_name);
		struct stat st;
		if (lstat(p, &st) == 0 && S_ISDIR(st.st_mode))
			remove_tree(p);
		else
			unlink(p);
		free(p);
	}
	if (d)
		closedir(d);
	rmdir(path);
}

int64_t now_ms(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec * 1000ll + t.tv_nsec / 1000000;
}

bool ends_with(const char *s, const char *end)
{
	size_t a = strlen(s), b = strlen(end);
	return a >= b && !strcasecmp(s + a - b, end);
}

int natural(const char *a, const char *b)
{
	const char *a0 = a, *b0 = b;
	while (*a && !isalnum((unsigned char)*a) && !(*a & 0x80)) a++;
	while (*b && !isalnum((unsigned char)*b) && !(*b & 0x80)) b++;
	while (*a && *b) {
		if (isdigit((unsigned char)*a) && isdigit((unsigned char)*b)) {
			char *ea, *eb;
			unsigned long long x = strtoull(a, &ea, 10), y = strtoull(b, &eb, 10);
			if (x != y)
				return x < y ? -1 : 1;
			a = ea, b = eb;
			continue;
		}
		int x = tolower((unsigned char)*a++), y = tolower((unsigned char)*b++);
		if (x != y)
			return x - y;
	}
	int r = (unsigned char)*a - (unsigned char)*b;
	return r ? r : strcmp(a0, b0);
}

/* While a computer has the drive, /games is an empty folder of the system. */
bool drive_here(void)
{
	struct stat a, b;
	if (getenv("RG_GAMES"))
		return access(GAMES, F_OK) == 0;
	return stat(GAMES, &a) == 0 && stat("/", &b) == 0 && a.st_dev != b.st_dev;
}

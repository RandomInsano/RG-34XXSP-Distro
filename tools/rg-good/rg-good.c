// Is this game a good copy? Looks its checksum up in the lists in /usr/share/good-games (made by tools/good-lists.py).
//   rg-good FILE...           the console comes from the folder, as in /games/roms/snes/Game.sfc
//   rg-good -c CONSOLE FILE...     "-" reads the game from a pipe: unzip -p Game.zip | rg-good -c snes -
// Archives must be unpacked first: their own checksums cover headers that the lists leave out.
// Exit status: 0 all are known and undamaged, 1 some are damaged, altered or unknown, 2 could not check.
#include <ctype.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define LISTS "/usr/share/good-games"
#define LARGEST (128u << 20)	// twice the largest cartridge

static const char *lists = LISTS;
static uint32_t table[256];

static uint32_t crc32(const uint8_t *data, size_t size)
{
	uint32_t crc = ~0u;
	while (size--) crc = table[(crc ^ *data++) & 255] ^ crc >> 8;
	return ~crc;
}

// The whole file, or NULL with errno set
static uint8_t *load(const char *path, size_t *size)
{
	FILE *file = strcmp(path, "-") ? fopen(path, "rb") : stdin;
	uint8_t *data = NULL;
	size_t room = 0, got;
	if (!file) return NULL;
	*size = 0;
	do {
		if (*size == room) {
			uint8_t *more = NULL;
			room = room ? room * 2 : 1 << 20;
			if (room > LARGEST) errno = EFBIG;
			else more = realloc(data, room);
			if (!more) goto failed;
			data = more;
		}
		errno = 0;
		*size += got = fread(data + *size, 1, room - *size, file);
	} while (got);
	if (ferror(file)) goto failed;
	if (file != stdin) fclose(file);
	return data;
failed:
	got = errno;
	free(data);
	if (file != stdin) fclose(file);
	errno = got ? got : EIO;
	return NULL;
}

// Finds the name of this copy. The lines are sorted, but reading them all takes a few ms.
static int find(FILE *list, const uint8_t *data, size_t size, char *name, size_t room)
{
	char start[32], line[1024];
	int length = snprintf(start, sizeof start, "%08X %zu ", (unsigned)crc32(data, size), size);
	rewind(list);
	while (fgets(line, sizeof line, list))
		if (!strncmp(line, start, length)) {
			line[strcspn(line, "\n")] = 0;
			snprintf(name, room, "%s", line + length);
			return 1;
		}
	return 0;
}

// The lists have N64 games in the console's own byte order, and other dumpers swapped pairs of bytes or groups of four
static void fix_n64_order(uint8_t *data, size_t size)
{
	if (size < 4) return;
	int swap = !memcmp(data, "\x37\x80\x40\x12", 4) ? 1 : !memcmp(data, "\x40\x12\x37\x80", 4) ? 3 : 0;
	for (size_t i = 0; swap && i + 4 <= size; i += 4) {
		uint8_t old[4];
		memcpy(old, data + i, 4);
		for (int k = 0; k < 4; k++) data[i + k] = old[k ^ swap];
	}
}

// Size of what dumpers and emulators put before the game itself, or 0
static size_t header(const char *console, const uint8_t *data, size_t size)
{
	if (!strcmp(console, "nes") && size > 16 && !memcmp(data, "NES\x1a", 4)) return 16;
	if (!strcmp(console, "lynx") && size > 64 && !memcmp(data, "LYNX", 4)) return 64;
	if (size > 512 && size % 1024 == 512 && (!strcmp(console, "snes") || !strcmp(console, "tg16") || !strcmp(console, "sms")))
		return 512;
	return 0;
}

// "[b]", "[b1]", "[T+Fre]" … : is there a tag that starts with one of these letters? Only GoodTools' own kinds, so not "[SLUS…]"
static int tagged(const char *name, const char *letters)
{
	for (const char *at = name; (at = strchr(at, '[')); at++) {
		if (!at[1] || !strchr(letters, at[1])) continue;
		if (at[1] == 'h' || at[1] == 'f') return 1;	// more letters may follow, as in "[hIR]"
		if (at[1] == 'T' ? at[2] == '+' || at[2] == '-' : at[2] == ']' || isdigit((unsigned char)at[2])) return 1;
	}
	return 0;
}

static const char *verdict(const char *name, int *fine)
{
	*fine = 0;
	if (tagged(name, "bx")) return "DAMAGED  known bad copy, it may crash or not start";
	if (tagged(name, "hftpT") || strstr(name, "(Hack)")) return "ALTERED  hacked, fixed, translated, pirated or with a trainer";
	*fine = 1;
	if (strstr(name, "[!]")) return "GOOD     verified copy";
	if (tagged(name, "o")) return "KNOWN    has extra data at its end, which rarely matters";
	return "KNOWN    not verified, but not known to be bad";
}

// The console from the folders in the path: the last one that has a list
static FILE *open_list(const char *console, const char *path, char *found, size_t room)
{
	char file[512], copy[4096];
	FILE *list = NULL;
	if (console) {
		snprintf(found, room, "%s", console);
		if (strchr(console, '/')) return NULL;
		snprintf(file, sizeof file, "%s/%s.txt", lists, console);
		return fopen(file, "r");
	}
	char *full = realpath(path, NULL), *slash;
	snprintf(copy, sizeof copy, "%s", full ? full : path);
	free(full);
	while (!list && (slash = strrchr(copy, '/'))) {
		*slash = 0;
		char *folder = strrchr(copy, '/');
		if (!folder || !folder[1]) continue;
		snprintf(found, room, "%s", folder + 1);
		snprintf(file, sizeof file, "%s/%s.txt", lists, folder + 1);
		list = fopen(file, "r");
	}
	return list;
}

static int check(const char *console, const char *path)
{
	char found[256] = "", name[1024];
	size_t size;
	FILE *list = open_list(console, path, found, sizeof found);
	if (!list) {
		fprintf(stderr, "rg-good: %s: no list for %s\n", path, console ? console : "this folder; name the console with -c");
		return 2;
	}
	uint8_t *data = load(path, &size);
	if (!data) {
		fprintf(stderr, "rg-good: %s: %s\n", path, strerror(errno));
		fclose(list);
		return 2;
	}
	int result = 1, fine = 0;
	if ((size > 6 && !memcmp(data, "7z\xbc\xaf\x27\x1c", 6)) || (size > 4 && !memcmp(data, "PK\3\4", 4)) || (size > 4 && !memcmp(data, "Rar!", 4))) {
		fprintf(stderr, "rg-good: %s: is an archive; unpack it first\n", path);
		result = 2;
	} else {
		if (!strcmp(found, "n64")) fix_n64_order(data, size);
		size_t skip = header(found, data, size);
		if (find(list, data, size, name, sizeof name) || (skip && find(list, data + skip, size - skip, name, sizeof name))) {
			printf("%s\n  %s\n  %s\n", path, verdict(name, &fine), name);
			result = !fine;
		} else printf("%s\n  UNKNOWN  not in the lists of 2016: damaged, altered, or newer than they are\n", path);
	}
	free(data);
	fclose(list);
	return result;
}

int main(int argc, char **argv)
{
	const char *console = NULL;
	int option, worst = 0;
	while ((option = getopt(argc, argv, "c:l:")) != -1) {
		if (option == 'c') console = optarg;
		else if (option == 'l') lists = optarg;	// other lists, for tests
		else return 2;
	}
	if (optind == argc) {
		fputs("usage: rg-good [-c CONSOLE] FILE...\n", stderr);
		return 2;
	}
	for (uint32_t i = 0; i < 256; i++) {
		uint32_t value = i;
		for (int bit = 0; bit < 8; bit++) value = value >> 1 ^ (value & 1 ? 0xedb88320 : 0);
		table[i] = value;
	}
	for (; optind < argc; optind++) {
		int result = check(console, argv[optind]);
		if (result > worst) worst = result;
	}
	return worst;
}

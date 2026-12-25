#include "front.h"
#include <locale.h>
#include <time.h>

int main(int argc, char **argv)
{
	setlocale(LC_CTYPE, "C.UTF-8");		/* names inside archives */
	if (getenv("RG_GAMES"))
		GAMES = getenv("RG_GAMES");
	if (getenv("RG_ROOT"))
		ROOT = getenv("RG_ROOT");
	signal(SIGPIPE, SIG_IGN);
	if (argc > 2 && !strcmp(argv[1], "play"))
		return play_main(argc - 2, argv + 2);
	if (argc > 1 && !strcmp(argv[1], "fit-cover"))
		return fit_cover_main();
	if (argc > 1 && !strcmp(argv[1], "names")) {	/* for the tests: how each name on standard input is read */
		char line[512];
		while (fgets(line, sizeof(line), stdin)) {
			struct traits t;
			struct note n[16];
			char title[256], key[256], rest[512];
			int count;
			line[strcspn(line, "\n")] = 0;
			int disc = disc_of(line, rest, sizeof(rest));
			read_name(rest, &t, n, 16, &count);
			read_title(rest, title, key, sizeof(title));
			printf("%s|%s|%d|%d|%x|%d", title, t.label, t.kind, disc, t.speaks, t.early);
			for (int i = 0; i < count; i++)
				printf("|%s=%s", n[i].tag, n[i].text);
			puts("");
		}
		return 0;
	}
	return ui_main();
}

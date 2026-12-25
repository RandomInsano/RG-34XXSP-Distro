#include "front.h"
#include <ctype.h>

const char *const LANG_NAME[NLANGS] = { "English", "Spanish", "French", "German", "Italian", "Portuguese", "Brazilian Portuguese",
	"Japanese", "Polish", "Russian", "Dutch", "Swedish", "Finnish", "Norwegian", "Danish", "Greek", "Korean", "Chinese", "Serbian" };
static const char *const GOOD_LANG[NLANGS] = { "Eng", "Spa", "Fre", "Ger", "Ita", "Por", "Bra", "Jap", "Pol", "Rus", "Dut", "Swe", "Fin", "Nor", "Dan", "Gre", "Kor", "Chi", "Ser" };
static const char *const SHORT_LANG[NLANGS] = { "En", "Es", "Fr", "De", "It", "Pt", "", "Ja", "Pl", "Ru", "Nl", "Sv", "Fi", "No", "Da", "El", "Ko", "Zh", "Sr" };
const char *const REGION_CHOICE[3] = { "USA", "Europe", "Japan" };

static const struct { const char *tag, *name; int lang; } REGIONS[] = {
	{ "U", "USA", ENG }, { "E", "Europe", ENG }, { "J", "Japan", JAP }, { "W", "World", ENG }, { "JU", "Japan and USA", ENG }, { "UE", "USA and Europe", ENG },
	{ "JUE", "Japan, USA and Europe", ENG }, { "UK", "United Kingdom", ENG }, { "A", "Australia", ENG }, { "As", "Asia", ENG }, { "B", "Brazil", POR },
	{ "C", "Canada", ENG }, { "Ch", "China", CHI }, { "D", "Netherlands", DUT }, { "NL", "Netherlands", DUT }, { "F", "France", FRE }, { "FC", "French Canada", FRE },
	{ "FN", "Finland", FIN }, { "G", "Germany", GER }, { "Gr", "Greece", GRE }, { "HK", "Hong Kong", ENG }, { "I", "Italy", ITA }, { "K", "Korea", KOR },
	{ "No", "Norway", NOR }, { "R", "Russia", RUS }, { "S", "Spain", SPA }, { "Sw", "Sweden", SWE }, { "Unk", "Unknown country", ENG },
	{ "USA", 0, ENG }, { "Europe", 0, ENG }, { "Japan", 0, JAP }, { "World", 0, ENG }, { "France", 0, FRE }, { "Germany", 0, GER }, { "Italy", 0, ITA },
	{ "Spain", 0, SPA }, { "Russia", 0, RUS }, { "Netherlands", 0, DUT }, { "Portugal", 0, POR }, { "Sweden", 0, SWE }, { "Denmark", 0, DAN }, { "Norway", 0, NOR },
	{ "Finland", 0, FIN }, { "Scandinavia", 0, ENG }, { "Australia", 0, ENG }, { "Asia", 0, ENG }, { "Korea", 0, KOR }, { "Taiwan", 0, CHI }, { "China", 0, CHI },
	{ "Canada", 0, ENG }, { "Brazil", 0, POR }, { "Poland", 0, POL }, { "Greece", 0, GRE }, { "Czech", 0, ENG }, { "Belgium", 0, ENG }, { "Austria", 0, GER },
	{ "Switzerland", 0, ENG }, { "South Africa", 0, ENG }, { "India", 0, ENG }, { "Hong Kong", 0, ENG }, { "Turkey", 0, ENG }, { "Croatia", 0, ENG },
	{ "Singapore", 0, ENG }, { "Israel", 0, ENG }, { "Ireland", 0, ENG }, { "Latin America", 0, ENG }, { "United Kingdom", 0, ENG }, { "UK", "United Kingdom", ENG } };

/* '#' stands for any digits, '*' for anything up to the end. Order matters: the first match counts. */
static const struct { const char *tag, *text; int kind; const char *word; } FLAGS[] = {
	{ "[!]", "Verified good dump", -1, 0 }, { "[!p]", "Closest known copy; a proper dump is still needed", -1, 0 },
	{ "[a#]", "Alternate copy of this release", -1, "alternate" }, { "[b#]", "Bad dump. It may crash or not start", PROBLEM, "bad dump" },
	{ "[o#]", "Overdump. The file has extra, useless data", PROBLEM, "overdump" }, { "[x]", "Thought to have a bad checksum", PROBLEM, "bad checksum" },
	{ "[c]", "Checksum is wrong on the original too; good dump", -1, 0 }, { "[f*", "Fixed to run better on emulators or flash carts", MODIFIED, "fixed" },
	{ "[t#]", "Trainer. A cheat menu was added", MODIFIED, "cheat menu" }, { "[hIR*", "Hacked. The dumping group’s intro was removed", MODIFIED, "intro removed" },
	{ "[hI*", "Hacked. A dumping group’s intro was added", MODIFIED, "intro added" }, { "[h#C]", "Hacked. Internal cartridge details changed", MODIFIED, "hacked" },
	{ "[h*", "Hacked by someone after release", MODIFIED, "hacked" }, { "[p#]", "Pirate copy", MODIFIED, "pirate" }, { "(Hack)", "ROM hack", MODIFIED, "hack" },
	{ "(Pirate)", "Pirate copy", MODIFIED, "pirate" }, { "(GC)", "Taken from the GameCube re-release", -1, "GameCube" }, { "(Unl)", "Unlicensed", -1, "unlicensed" },
	{ "(PD)", "Public domain or freeware", -1, 0 }, { "(PC10)", "PlayChoice-10 arcade version", -1, "PlayChoice-10" },
	{ "(BS)", "Satellaview broadcast version", -1, "Satellaview" }, { "[C]", "Game Boy Color version", -1, "Color" }, { "[S]", "Has Super Game Boy features", -1, 0 } };
static const struct { const char *start, *word, *text; } EARLY[] = { { "Alpha", "alpha", 0 }, { "Beta", "beta", 0 }, { "Proto", "prototype", 0 },
	{ "Pre-Release", "pre-release", 0 }, { "Kiosk Demo", "kiosk demo", "Demo, not the full game" }, { "Debug Version", "debug version", 0 }, { "Demo", "demo", "Demo, not the full game" },
	{ "Taikenban", "demo", "Demo, not the full game" }, { "Otameshi", "demo", "Demo, not the full game" }, { "Sample", "sample", "Demo, not the full game" },
	{ "Trade Demo", "demo", "Demo, not the full game" }, { "Preview", "preview", "Demo, not the full game" } };

static bool matches(const char *p, const char *s)
{
	for (; *p; p++) {
		if (*p == '*')
			return true;
		if (*p == '#') {
			while (isdigit((unsigned char)*s)) s++;
		} else if (*s++ != *p)
			return false;
	}
	return !*s;
}

static int region(const char *s, size_t n)
{
	for (size_t i = 0; i < sizeof(REGIONS) / sizeof(*REGIONS); i++)
		if (strlen(REGIONS[i].tag) == n && !strncmp(REGIONS[i].tag, s, n))
			return i;
	return -1;
}
static const char *region_name(int i) { return REGIONS[i].name ? REGIONS[i].name : REGIONS[i].tag; }

static void append(char *s, size_t size, const char *sep, const char *more)
{
	size_t n = strlen(s);
	snprintf(s + n, size - n, "%s%s", n ? sep : "", more);
}

void read_name(const char *name, struct traits *t, struct note *notes, int max, int *count)
{
	char extras[96] = "", rev[32] = "", trans[48] = "";
	int lang = -1, place = ENG, n = 0;
	uint32_t langs = 0;
	bool multi = false;
	memset(t, 0, sizeof(*t));
	for (const char *s = name; (s = strpbrk(s, "(["));) {
		const char *e = strchr(s, *s == '(' ? ')' : ']');
		char tag[48], body[48], text[160] = "", word[48] = "";
		if (!e)
			break;
		size_t len = e + 1 - s;
		if (len >= sizeof(tag)) {
			s = e + 1;
			continue;
		}
		memcpy(tag, s, len), tag[len] = 0;
		memcpy(body, s + 1, len - 2), body[len - 2] = 0;
		s = e + 1;
		int r, k, a = 0;
		char more[32] = "";
		if (tag[0] == '(' && (r = region(body, len - 2)) >= 0) {
			snprintf(t->region, sizeof(t->region), "%s", region_name(r));
			place = REGIONS[r].lang;
			snprintf(text, sizeof(text), "Released in %s", t->region);
			goto add;
		}
		if (tag[0] == '[' && body[0] == 'T' && (body[1] == '+' || body[1] == '-') && strlen(body) >= 5) {
			t->kind = t->kind == PROBLEM ? PROBLEM : TRANSLATION;
			t->old = body[1] == '-';
			for (k = 0; k < NLANGS; k++)
				if (!strncmp(body + 2, GOOD_LANG[k], 3))
					lang = k;
			snprintf(trans, sizeof(trans), "%s", lang >= 0 ? LANG_NAME[lang] : tmp("%.3s", body + 2));
			snprintf(more, sizeof(more), "%s", body + 5);
			char *by = strchr(more, '_');
			if (by)
				*by = 0;
			snprintf(text, sizeof(text), "%s %s fan translation%s%s%s%s", t->old ? "Older" : "Newest", trans,
				more[0] ? ", " : "", more, by ? " by " : "", by ? by + 1 : "");
			goto add;
		}
		if (tag[0] == '(' && sscanf(body, "M%d%n", &k, &a) == 1 && !body[a]) {
			multi = true;
			snprintf(text, sizeof(text), "%d languages, chosen in the game", k);
			goto add;
		}
		if (tag[0] == '(' && ((!strncmp(body, "V", 1) && isdigit((unsigned char)body[a = 1])) || (!strncmp(body, "v", 1) && isdigit((unsigned char)body[a = 1])) ||
				(!strncmp(body, "REV", 3) && isdigit((unsigned char)body[a = 3])) || (!strncmp(body, "PRG", 3) && isdigit((unsigned char)body[a = 3])) ||
				(!strncmp(body, "Rev ", 4) && isalnum((unsigned char)body[a = 4])))) {
			t->rev = isdigit((unsigned char)body[a]) ? strtof(body + a, NULL) : body[a] - 'A' + 1;
			if (a == 1)
				snprintf(rev, sizeof(rev), "version %.20s", body + 1);
			else if (isdigit((unsigned char)body[a]))
				snprintf(rev, sizeof(rev), "revision %g", t->rev);
			else
				snprintf(rev, sizeof(rev), "revision %.20s", body + a);
			snprintf(text, sizeof(text), "%c%s", toupper((unsigned char)rev[0]), rev + 1);
			goto add;
		}
		for (size_t i = 0; i < sizeof(FLAGS) / sizeof(*FLAGS); i++)
			if (matches(FLAGS[i].tag, tag)) {
				if (FLAGS[i].kind == PROBLEM || (FLAGS[i].kind >= 0 && t->kind == RELEASE))
					t->kind = FLAGS[i].kind;
				t->verified |= !strcmp(tag, "[!]");
				snprintf(text, sizeof(text), "%s", FLAGS[i].text);
				snprintf(word, sizeof(word), "%s", FLAGS[i].word ? FLAGS[i].word : "");
				goto add;
			}
		if (tag[0] == '(') {
			for (size_t i = 0; i < sizeof(EARLY) / sizeof(*EARLY); i++)
				if (!strncasecmp(body, EARLY[i].start, strlen(EARLY[i].start))) {
					t->early = true;
					snprintf(word, sizeof(word), "%s", EARLY[i].word);
					snprintf(text, sizeof(text), "%s", EARLY[i].text ? EARLY[i].text : tmp("%c%s, not the final release", toupper((unsigned char)word[0]), word + 1));
					goto add;
				}
			/* No-Intro and Redump: "(USA, Europe)", then "(En,Fr,De)" */
			char places[64] = "";
			int first = -1;
			for (const char *p = body; p;) {
				const char *q = strstr(p, ", ");
				r = region(p, q ? (size_t)(q - p) : strlen(p));
				if (r < 0) { first = -1; break; }
				if (first < 0) first = r;
				append(places, sizeof(places), q ? ", " : " and ", region_name(r));
				p = q ? q + 2 : NULL;
			}
			if (first >= 0) {
				snprintf(t->region, sizeof(t->region), "%s", places);
				place = REGIONS[first].lang;
				snprintf(text, sizeof(text), "Released in %s", places);
				goto add;
			}
			uint32_t set = 0;
			char list[120] = "";
			const char *p = body;
			for (; isupper((unsigned char)p[0]) && islower((unsigned char)p[1]); p += 3) {
				for (k = 0; k < NLANGS; k++)
					if (!strncmp(p, SHORT_LANG[k], 2) && SHORT_LANG[k][0])
						break;
				if (k < NLANGS)
					set |= 1u << k;
				append(list, sizeof(list), ", ", k < NLANGS ? LANG_NAME[k] : "other");
				p += p[2] == '-' ? 3 : 0;	/* (En,Pt-BR) */
				if (!p[2]) { p += 2; break; }
				if (p[2] != ',' && p[2] != '+') break;
			}
			if (set && !*p) {
				langs = set;
				snprintf(text, sizeof(text), "%s%s", __builtin_popcount(set) > 1 ? tmp("%d languages: ", __builtin_popcount(set)) : "", list);
				goto add;
			}
			if (!strchr(name, '[')) {
				snprintf(word, sizeof(word), "%s", body);
				snprintf(text, sizeof(text), "Name of this edition");
				goto add;
			}
		}
		snprintf(text, sizeof(text), "Not a tag this app knows");
add:
		if (word[0]) {
			append(extras, sizeof(extras), ", ", word);
			t->extras++;
		}
		if (notes && n < max) {
			snprintf(notes[n].tag, sizeof(notes[n].tag), "%s", tag);
			snprintf(notes[n].text, sizeof(notes[n].text), "%s", text);
		}
		n++;
	}
	if (count)
		*count = n < max ? n : max;
	if (t->kind == TRANSLATION || trans[0])
		snprintf(t->label, sizeof(t->label), "%s translation%s", trans, t->old ? ", older" : "");
	else {
		snprintf(t->label, sizeof(t->label), "%s", t->region[0] ? t->region : "Unknown region");
		if (rev[0])
			append(t->label, sizeof(t->label), ", ", rev);
	}
	if (extras[0])
		append(t->label, sizeof(t->label), ", ", extras);
	t->speaks = trans[0] ? (lang >= 0 ? 1u << lang : 0) : langs ? langs :
		multi && !strcmp(t->region, "Europe") ? 1u << ENG | 1u << FRE | 1u << GER : 1u << place;
}

int disc_of(const char *name, char *without, size_t size)
{
	static const char *const WORDS[] = { "(Disc ", "(Disk ", "(CD ", "(CD" };
	snprintf(without, size, "%s", name);
	for (size_t i = 0; i < sizeof(WORDS) / sizeof(*WORDS); i++) {
		char *s = strcasestr(without, WORDS[i]);
		if (!s)
			continue;
		const char *d = s + strlen(WORDS[i]);
		int n = isdigit((unsigned char)*d) ? atoi(d) : isalpha((unsigned char)*d) && !isalpha((unsigned char)d[1]) ? toupper((unsigned char)*d) - 'A' + 1 : 0;
		char *e = strchr(s, ')');
		if (n < 1 || n > 30 || !e)
			continue;
		if (s > without && s[-1] == ' ')
			s--;
		memmove(s, e + 1, strlen(e + 1) + 1);
		return n;
	}
	return 0;
}

void read_title(const char *name, char *title, char *key, size_t size)
{
	static const char *const ARTICLES[] = { "The", "A", "An", "Le", "La", "Les", "L'", "Die", "Der", "Das", "El", "Los", "Las", "Il", "Lo", "Gli", "I", "De", "Het", "Os", "As", "O" };
	size_t n = strcspn(name, "([");
	if (!n)
		n = strlen(name);
	while (n && name[n - 1] == ' ') n--;
	snprintf(title, size, "%.*s", (int)n, name);
	snprintf(key, size, "%s", title);
	for (size_t i = 0; i < sizeof(ARTICLES) / sizeof(*ARTICLES); i++) {
		char find[16];
		int m = snprintf(find, sizeof(find), ", %s", ARTICLES[i]);
		char *s = strstr(key, find);
		if (!s || (s[m] && strncmp(s + m, " - ", 3)))
			continue;
		memmove(s, s + m, strlen(s + m) + 1);
		snprintf(title, size, "%s%s%s", ARTICLES[i], ends_with(ARTICLES[i], "'") ? "" : " ", key);
		return;
	}
	if (!strncasecmp(key, "The ", 4) && key[4])
		memmove(key, key + 4, strlen(key + 4) + 1);
}

bool hidden_by(const struct traits *t, const struct prefs *p)
{
	return (!p->problems && (t->kind == PROBLEM || t->old)) || (!p->translations && t->kind == TRANSLATION) || (!p->modified && t->kind == MODIFIED);
}

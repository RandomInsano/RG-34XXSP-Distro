#include "front.h"
#include <math.h>
#define STB_TRUETYPE_IMPLEMENTATION
#include <stb/stb_truetype.h>
#define STB_IMAGE_IMPLEMENTATION
#define STBI_ONLY_JPEG
#define STBI_ONLY_PNG
#include <stb/stb_image.h>
#define STB_IMAGE_WRITE_IMPLEMENTATION
#include <stb/stb_image_write.h>
#define STB_IMAGE_RESIZE_IMPLEMENTATION
#include <stb/stb_image_resize2.h>

color screen[W * H];
static int cx0, cy0, cx1 = W, cy1 = H;
static stbtt_fontinfo font[2];

void draw_init(void)
{
	for (int i = 0; i < 2; i++) {
		char *path = fmt("%s/data/NotoSans-%s.ttf", ROOT, i ? "Bold" : "Regular"), *f = read_file(path, NULL);
		if (!f || !stbtt_InitFont(&font[i], (unsigned char *)f, 0)) {
			fprintf(stderr, "rg-front: cannot read %s\n", path);
			exit(1);
		}
		free(path);
	}
}

void clip(int x, int y, int w, int h)
{
	cx0 = x < 0 ? 0 : x, cy0 = y < 0 ? 0 : y;
	cx1 = x + w > W ? W : x + w, cy1 = y + h > H ? H : y + h;
}
void unclip(void) { cx0 = cy0 = 0, cx1 = W, cy1 = H; }

static inline color mix(color a, color b, unsigned t)	/* t: 0 (a) to 256 (b) */
{
	unsigned rb = ((a & 0xff00ff) * (256 - t) + (b & 0xff00ff) * t) >> 8 & 0xff00ff;
	unsigned g = ((a & 0xff00) * (256 - t) + (b & 0xff00) * t) >> 8 & 0xff00;
	return rb | g;
}
static inline void dot(int x, int y, color c, int alpha)
{
	if (x >= cx0 && x < cx1 && y >= cy0 && y < cy1 && alpha > 0)
		screen[y * W + x] = alpha >= 255 ? c : mix(screen[y * W + x], c, alpha + (alpha >> 7));
}
void fill(int x, int y, int w, int h, color c, int alpha)
{
	int x1 = x + w < cx1 ? x + w : cx1, y1 = y + h < cy1 ? y + h : cy1;
	for (int j = y > cy0 ? y : cy0; j < y1; j++)
		for (int i = x > cx0 ? x : cx0; i < x1; i++)
			screen[j * W + i] = alpha >= 255 ? c : mix(screen[j * W + i], c, alpha + (alpha >> 7));
}
/* How much of pixel (i, j) lies inside a rounded box: 0 to 255 */
static int inside(int i, int j, int w, int h, int r)
{
	int dx = i < r ? r - i : i >= w - r ? i - (w - r) + 1 : 0, dy = j < r ? r - j : j >= h - r ? j - (h - r) + 1 : 0;
	if (i < 0 || j < 0 || i >= w || j >= h)
		return 0;
	if (!dx || !dy)
		return 255;
	float d = r + 0.5f - hypotf(dx - 0.5f, dy - 0.5f);
	return d >= 1 ? 255 : d <= 0 ? 0 : (int)(d * 255);
}
void box(int x, int y, int w, int h, int r, color c, int alpha)
{
	r = r > h / 2 ? h / 2 : r;
	r = r > w / 2 ? w / 2 : r;
	fill(x, y + r, w, h - 2 * r, c, alpha);
	for (int j = 0; j < r; j++) {
		fill(x + r, y + j, w - 2 * r, 1, c, alpha), fill(x + r, y + h - 1 - j, w - 2 * r, 1, c, alpha);
		for (int i = 0; i < r; i++) {
			int a = inside(i, j, w, h, r) * alpha / 255;
			dot(x + i, y + j, c, a), dot(x + w - 1 - i, y + j, c, a);
			dot(x + i, y + h - 1 - j, c, a), dot(x + w - 1 - i, y + h - 1 - j, c, a);
		}
	}
}
void ring(int x, int y, int w, int h, int r, int t, color c)
{
	for (int j = 0; j < h; j++)
		for (int i = 0; i < w; i++) {
			if (j >= r + t && j < h - r - t && i == t)
				i = w - t;
			int in = inside(i - t, j - t, w - 2 * t, h - 2 * t, r > t ? r - t : 1);
			dot(x + i, y + j, c, inside(i, j, w, h, r) * (255 - in) / 255);
		}
}
void picture(const struct image *p, int x, int y, int r, int dim)
{
	for (int j = 0; j < p->h; j++) {
		if (y + j < cy0 || y + j >= cy1)
			continue;
		for (int i = 0; i < p->w; i++)
			dot(x + i, y + j, dim ? mix(p->px[j * p->w + i], BG, dim) : p->px[j * p->w + i], (j < r || j >= p->h - r) ? inside(i, j, p->w, p->h, r) : 255);
	}
}

/* ---- text ---- */
struct glyph { uint32_t key; int16_t w, h, x, y; float advance; unsigned char *px; };
static struct glyph cache[2048];

static uint32_t next_char(const char **s)
{
	const unsigned char *p = (const unsigned char *)*s;
	uint32_t c = *p++;
	int more = c >= 0xf0 ? 3 : c >= 0xe0 ? 2 : c >= 0xc0 ? 1 : 0;
	if (more)
		c &= 0x3f >> more;
	while (more-- && (*p & 0xc0) == 0x80)
		c = c << 6 | (*p++ & 0x3f);
	*s = (const char *)p;
	return c;
}
static const struct glyph *glyph(uint32_t c, int size, bool bold)
{
	uint32_t key = c | size << 21 | (uint32_t)bold << 31;
	struct glyph *g = &cache[(key * 2654435761u) >> 21];
	if (g->key != key) {
		float k = stbtt_ScaleForMappingEmToPixels(&font[bold], size);
		int adv, lsb, w, h, x, y;
		free(g->px);
		stbtt_GetCodepointHMetrics(&font[bold], c, &adv, &lsb);
		g->px = stbtt_GetCodepointBitmap(&font[bold], k, k, c, &w, &h, &x, &y);
		g->key = key, g->w = w, g->h = h, g->x = x, g->y = y, g->advance = adv * k;
	}
	return g;
}
static float width_n(int size, bool bold, const char *s, const char *end)
{
	float w = 0;
	while (*s && (!end || s < end))
		w += glyph(next_char(&s), size, bold)->advance;
	return w;
}
int text_width(int size, bool bold, const char *s) { return ceilf(width_n(size, bold, s, NULL)); }

static float draw_n(float x, int base, int size, bool bold, color c, const char *s, const char *end)
{
	while (*s && (!end || s < end)) {
		const struct glyph *g = glyph(next_char(&s), size, bold);
		int gx = (int)(x + 0.5f) + g->x;
		if (gx < cx1 && gx + g->w > cx0 && base + g->y < cy1)
			for (int j = 0; j < g->h; j++)
				for (int i = 0; i < g->w; i++)
					if (g->px[j * g->w + i])
						dot(gx + i, base + g->y + j, c, g->px[j * g->w + i]);
		x += g->advance;
	}
	return x;
}
int text(int x, int middle, int size, bool bold, color c, const char *s, int max)
{
	int base = middle + (int)(size * 0.357f + 0.5f), w = text_width(size, bold, s);
	if (max <= 0 || w <= max) {
		draw_n(x, base, size, bold, c, s, NULL);
		return w;
	}
	float dots = width_n(size, bold, "…", NULL), used = 0;
	const char *p = s, *end = s;
	while (*p) {
		used += glyph(next_char(&p), size, bold)->advance;
		if (used + dots > max)
			break;
		end = p;
	}
	while (end > s && end[-1] == ' ') end--;
	draw_n(draw_n(x, base, size, bold, c, s, end), base, size, bold, c, "…", NULL);
	return max;
}
int paragraph(int x, int y, int w, int size, bool bold, color c, const char *s, int line, int max, bool draw)
{
	int lines = 0;
	while (*s && lines < max) {
		const char *end = s, *p = s;
		while (*p) {	/* as many words as fit; a longer word is cut */
			const char *q = p + strcspn(p, " ");
			if (width_n(size, bold, s, q) > w) {
				if (p == s) {
					for (const char *k = p, *t; k < q; k = t) {
						t = k;
						next_char(&t);
						if (width_n(size, bold, s, t) > w)
							break;
						end = t;
					}
					if (end == s)
						next_char(&end);
				}
				break;
			}
			end = q;
			p = q + (*q == ' ');
			if (!*q)
				break;
		}
		lines++;
		if (draw) {
			int mid = y + (lines - 1) * line + line / 2;
			if (lines == max && *end)
				text(x, mid, size, bold, c, s, w);
			else
				draw_n(x, mid + (int)(size * 0.357f + 0.5f), size, bold, c, s, end);
		}
		s = end + (*end == ' ');
	}
	return lines * line;
}

/* ---- pictures ---- */
static struct image *new_image(int w, int h)
{
	struct image *p = malloc(sizeof(*p));
	*p = (struct image){ w, h, malloc((size_t)w * h * 4) };
	return p;
}
void free_image(struct image *p) { if (p) free(p->px), free(p); }
struct image *load_image(const char *path)
{
	int w, h, n;
	unsigned char *s = stbi_load(path, &w, &h, &n, 3);
	if (!s)
		return NULL;
	struct image *p = new_image(w, h);
	for (int i = 0; i < w * h; i++)
		p->px[i] = s[i * 3] << 16 | s[i * 3 + 1] << 8 | s[i * 3 + 2];
	stbi_image_free(s);
	return p;
}
struct image *fit_image(const struct image *p, int w, int h)
{
	struct image *q = new_image(w, h);
	stbir_resize_uint8_linear((unsigned char *)p->px, p->w, p->h, 0, (unsigned char *)q->px, w, h, 0, STBIR_4CHANNEL);
	return q;
}
bool save_jpeg(const char *path, const struct image *p)
{
	unsigned char *s = malloc((size_t)p->w * p->h * 3);
	for (int i = 0; i < p->w * p->h; i++)
		s[i * 3] = p->px[i] >> 16, s[i * 3 + 1] = p->px[i] >> 8, s[i * 3 + 2] = p->px[i];
	char *part = fmt("%s.part", path);
	bool ok = stbi_write_jpg(part, p->w, p->h, 3, s, 90) && rename(part, path) == 0;
	free(part), free(s);
	return ok;
}

/* ---- pieces shared by the menus and the pause screen ---- */
void row(int x, int y, int w, int h, const char *label, const char *value, bool lit)
{
	box(x, y, w, h, 8, lit ? LIT : CARD, 255);
	int vw = value && *value ? text_width(20, false, value) : 0, room = w - 32 - (vw ? vw + 16 : 0);
	int lw = text_width(20, true, label);
	if (lw > room && vw > w / 2 - 16)
		vw = w - 48 - (lw < w / 2 ? lw : w / 2 - 16), room = w - 48 - vw;
	text(x + 16, y + h / 2, 20, true, lit ? INK : TEXT, label, room);
	if (vw)
		text(x + w - 16 - vw, y + h / 2, 20, false, lit ? INK : DIM, value, vw);
}
void fade_edges(int x, int y, int w, int h, bool up, bool down)
{
	for (int i = 0; i < 32; i++) {
		if (up)
			fill(x, y + i, w, 1, BG, 255 - i * 8);
		if (down)
			fill(x, y + h - 1 - i, w, 1, BG, 255 - i * 8);
	}
}
void battery(bool alone)
{
	int level = battery_level();
	if (level < 0)
		return;
	color c = level > 15 ? 0xd5dae2 : 0xff9c8f;
	const char *s = tmp("%d%%", level);
	int w = text_width(18, false, s), x = W - 20 - 34, y = H - 23;
	if (alone)
		box(x - w - 18, y - 16, w + 62, 32, 8, BAR, 180);
	text(x - 8 - w, y, 18, false, c, s, 0);
	box(x, y - 8, 30, 16, 4, c, 255);
	box(x + 2, y - 6, 26, 12, 2, BAR, 255);
	fill(x + 4, y - 4, (22 * level + 50) / 100, 8, c, 255);
	box(x + 31, y - 4, 3, 8, 1, c, 255);
}
void bottom_bar(const struct hint *h, int n, int alpha)
{
	static color under[W * 46];
	if (alpha <= 0)
		return;
	unclip();
	if (alpha < 255)
		memcpy(under, screen + (H - 46) * W, sizeof(under));
	fill(0, H - 46, W, 46, BAR, 255);
	for (int i = 0, x = 20; i < n; i++) {
		int w = text_width(16, true, h[i].key) + 12;
		w = w < 26 ? 26 : w;
		box(x, H - 36, w, 26, 13, 0x3a414e, 255);
		text(x + (w - text_width(16, true, h[i].key)) / 2, H - 23, 16, true, WHITE, h[i].key, 0);
		x += w + 8;
		x += text(x, H - 23, 18, false, 0xd5dae2, h[i].label, 0) + 18;
	}
	battery(false);
	if (alpha < 255)
		for (int i = 0; i < W * 46; i++)
			screen[(H - 46) * W + i] = mix(under[i], screen[(H - 46) * W + i], alpha);
}

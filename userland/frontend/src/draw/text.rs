//! Text: Noto Sans, regular and bold.

use std::collections::HashMap;
use std::fmt;

use swash::FontRef;
use swash::scale::image::Image;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;

use super::area::SCREEN;
use super::canvas::{Canvas, part};
use super::colour::{Opacity, SHADE, SOLID, mix, share};
use super::pixel::Pixel;

const REGULAR: &[u8] = include_bytes!("fonts/NotoSans-Regular.ttf");
const BOLD: &[u8] = include_bytes!("fonts/NotoSans-Bold.ttf");
/// The copies of a text that make its shadow: where, and how dark.
const SHADOW: [((i32, i32), Opacity); 5] = [
    ((0, 1), 130),
    ((-1, 1), 70),
    ((1, 1), 70),
    ((0, 0), 70),
    ((0, 2), 70),
];
const DOTS: &str = "…";

/// How thick letters are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    /// For reading.
    Regular,
    /// For titles and labels.
    Bold,
}

/// How a text looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// The size of the letters, in pixels.
    pub size: u8,
    /// How thick they are.
    pub weight: Weight,
    /// Their colour.
    pub colour: Pixel,
    /// How much of them can be seen.
    pub seen: Opacity,
}

impl Style {
    /// Regular letters.
    #[must_use]
    pub const fn regular(size: u8, colour: Pixel) -> Self {
        Self {
            size,
            weight: Weight::Regular,
            colour,
            seen: SOLID,
        }
    }

    /// Bold letters.
    #[must_use]
    pub const fn bold(size: u8, colour: Pixel) -> Self {
        Self {
            size,
            weight: Weight::Bold,
            colour,
            seen: SOLID,
        }
    }

    /// The same with another colour.
    #[must_use]
    pub const fn with_colour(self, colour: Pixel) -> Self {
        Self { colour, ..self }
    }

    /// The same, partly see-through.
    #[must_use]
    pub const fn faint(self, seen: Opacity) -> Self {
        Self { seen, ..self }
    }

    /// From the middle of a line of text down to where its letters stand.
    fn baseline(self) -> i32 {
        (f32::from(self.size) * 0.357).round() as i32
    }
}

/// The room for a text of several lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// The widest a line may be.
    pub width: i32,
    /// From one line to the next.
    pub line_height: i32,
    /// The most lines. If the text needs more, the last one ends in dots.
    pub max_lines: usize,
}

/// A letter, drawn once and kept.
struct Glyph {
    picture: Image,
    advance: f32,
}

/// The fonts, with every letter drawn so far.
#[derive(Default)]
pub struct Fonts {
    context: ScaleContext,
    glyphs: HashMap<(char, u8, Weight), Glyph>,
}

impl fmt::Debug for Fonts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let glyphs = self.glyphs.len();
        formatter
            .debug_struct("Fonts")
            .field("glyphs", &glyphs)
            .finish_non_exhaustive()
    }
}

impl Fonts {
    fn glyph(&mut self, letter: char, style: Style) -> &Glyph {
        let Self { context, glyphs } = self;
        glyphs
            .entry((letter, style.size, style.weight))
            .or_insert_with(|| {
                draw(context, letter, style).unwrap_or(Glyph {
                    picture: Image::new(),
                    advance: 0.0,
                })
            })
    }

    fn width(&mut self, style: Style, text: &str) -> f32 {
        let mut width = 0.0;
        for letter in text.chars() {
            width += self.glyph(letter, style).advance;
        }
        width
    }

    /// The start of a text that fits in `width`, at least one letter of it.
    fn fitting<'a>(&mut self, style: Style, text: &'a str, width: f32) -> &'a str {
        let mut used = 0.0;
        for (i, (place, letter)) in text.char_indices().enumerate() {
            used += self.glyph(letter, style).advance;
            if used > width && i > 0 {
                return text.get(..place).unwrap_or(text);
            }
        }
        text
    }

    /// As many words as fit in `width`, and the rest. A word that is too long alone is cut.
    fn line<'a>(&mut self, style: Style, text: &'a str, width: f32) -> (&'a str, &'a str) {
        let mut end = None;
        let ends = text.match_indices(' ').map(|(place, _)| place);
        for place in ends.chain([text.len()]) {
            let words = text.get(..place).unwrap_or(text);
            if self.width(style, words) > width {
                break;
            }
            end = Some(words);
        }
        let line = end.unwrap_or_else(|| self.fitting(style, text, width));
        let rest = text.get(line.len()..).unwrap_or_default();
        (line, rest.strip_prefix(' ').unwrap_or(rest))
    }
}

fn draw(context: &mut ScaleContext, letter: char, style: Style) -> Option<Glyph> {
    let data = match style.weight {
        Weight::Regular => REGULAR,
        Weight::Bold => BOLD,
    };
    let font = FontRef::from_index(data, 0)?;
    let size = f32::from(style.size);
    let id = font.charmap().map(letter);
    let mut scaler = context.builder(font).size(size).build();
    Some(Glyph {
        picture: Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .render(&mut scaler, id)
            .unwrap_or_default(),
        advance: font.glyph_metrics(&[]).scale(size).advance_width(id),
    })
}

impl Canvas {
    /// How wide a line of text is.
    pub fn text_width(&mut self, style: Style, text: &str) -> i32 {
        self.fonts.width(style, text).ceil() as i32
    }

    /// Draws a line of text with its middle at this height. Gives its width.
    pub fn text(&mut self, at: (i32, i32), style: Style, text: &str) -> i32 {
        self.letters((at.0 as f32, at.1), style, text);
        self.text_width(style, text)
    }

    /// Draws a line of text, cut with dots at `width`. Gives the width it took.
    pub fn text_within(&mut self, at: (i32, i32), style: Style, text: &str, width: i32) -> i32 {
        let whole = self.text_width(style, text);
        if whole <= width {
            return self.text(at, style, text);
        }
        let room = (width - self.text_width(style, DOTS)) as f32;
        let cut = self.fonts.fitting(style, text, room).trim_end_matches(' ');
        let end = self.letters((at.0 as f32, at.1), style, cut);
        self.letters((end, at.1), style, DOTS);
        width
    }

    /// How high a text of several lines is.
    pub fn paragraph_height(&mut self, style: Style, block: Block, text: &str) -> i32 {
        let (mut lines, mut rest) = (0, text);
        while !rest.is_empty() && lines < block.max_lines {
            rest = self.fonts.line(style, rest, block.width as f32).1;
            lines += 1;
        }
        lines as i32 * block.line_height
    }

    /// Draws a text of several lines, from its top left corner. Gives its height.
    pub fn paragraph(&mut self, at: (i32, i32), style: Style, block: Block, text: &str) -> i32 {
        self.paragraph_after(at, style, block, ("", style.colour, text))
    }

    /// The same, after a first part in another colour, which it follows on the same line.
    pub fn paragraph_after(
        &mut self,
        at: (i32, i32),
        style: Style,
        block: Block,
        (first, colour, text): (&str, Pixel, &str),
    ) -> i32 {
        let whole = [first, text].join(if first.is_empty() || text.is_empty() {
            ""
        } else {
            " "
        });
        let (mut top, mut rest) = (at.1, whole.as_str());
        for number in 1..=block.max_lines {
            if rest.is_empty() {
                break;
            }
            // How far the first part still goes.
            let left = (first.len() + rest.len()).saturating_sub(whole.len());
            let place = (at.0, top + block.line_height / 2);
            let (line, after) = self.fonts.line(style, rest, block.width as f32);
            if number == block.max_lines {
                let colour = if left == 0 { style.colour } else { colour };
                self.text_within(place, style.with_colour(colour), rest, block.width);
            } else {
                let (start, end) = line.split_at_checked(left).unwrap_or((line, ""));
                let from = self.letters((at.0 as f32, place.1), style.with_colour(colour), start);
                self.letters((from, place.1), style, end);
            }
            rest = after;
            top += block.line_height;
        }
        top - at.1
    }

    /// The same as `paragraph`, with a soft shadow, for text on a picture.
    pub(super) fn shadowed(&mut self, at: (i32, i32), style: Style, block: Block, text: &str) {
        let shadow = style.with_colour(SHADE);
        for ((right, down), seen) in SHADOW {
            let place = (at.0 + right, at.1 + down);
            self.paragraph(place, shadow.faint(seen), block, text);
        }
        self.paragraph(at, style, block, text);
    }

    /// Draws letters next to each other, and gives the place for the next.
    fn letters(&mut self, (start, middle): (f32, i32), style: Style, text: &str) -> f32 {
        let baseline = middle + style.baseline();
        let mut place = start;
        let mut fonts = std::mem::take(&mut self.fonts);
        for letter in text.chars() {
            let glyph = fonts.glyph(letter, style);
            let x = (place + 0.5) as i32 + glyph.picture.placement.left;
            if x < SCREEN.w {
                self.glyph((x, baseline - glyph.picture.placement.top), glyph, style);
            }
            place += glyph.advance;
        }
        self.fonts = fonts;
        place
    }

    fn glyph(&mut self, (left, top): (i32, i32), glyph: &Glyph, style: Style) {
        let width = glyph.picture.placement.width.max(1) as usize;
        for (row, y) in glyph.picture.data.chunks(width).zip(top..) {
            let (hidden, to) = self.row_from(left, y, row.len() as i32);
            for (pixel, opacity) in to.iter_mut().zip(row.iter().skip(hidden)) {
                let seen = share(part(*opacity, style.seen));
                *pixel = mix(*pixel, style.colour, seen);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::SCREEN_WIDTH;
    use crate::draw::colour::WHITE;

    const STYLE: Style = Style::regular(20, WHITE);

    /// The columns that have something in them.
    fn columns(canvas: &Canvas) -> Vec<usize> {
        let places = canvas.pixels().iter().enumerate();
        let mut columns: Vec<_> = places
            .filter(|(_, pixel)| **pixel != [0; 4])
            .map(|(place, _)| place % SCREEN_WIDTH)
            .collect();
        columns.sort_unstable();
        columns.dedup();
        columns
    }

    #[test]
    fn a_long_line_is_cut_at_its_width() {
        let mut canvas = Canvas::default();
        let text = "Pokémon ½ and much, much more";
        assert_eq!(canvas.text_within((10, 50), STYLE, text, 100), 100);
        let columns = columns(&canvas);
        assert!(columns[0] >= 10 && columns[columns.len() - 1] <= 110);
        assert!(columns.len() > 50);
        assert!(canvas.text_width(STYLE, text) > 200);
    }

    #[test]
    fn words_wrap_and_no_letter_is_lost() {
        let mut fonts = Fonts::default();
        let text = "A few words and averyveryverylongwordthatdoesnotfit at the end";
        let (mut lines, mut rest) = (Vec::new(), text);
        while !rest.is_empty() {
            let (line, after) = fonts.line(STYLE, rest, 120.0);
            assert!(fonts.width(STYLE, line) <= 120.0, "{line}");
            assert!(!line.is_empty());
            lines.push(line);
            rest = after;
        }
        assert_eq!(lines[0], "A few words");
        assert_eq!(lines.concat().replace(' ', ""), text.replace(' ', ""));
        // Even one letter that does not fit gets a line.
        assert_eq!(fonts.line(STYLE, "WW", 1.0), ("W", "W"));
    }

    #[test]
    fn a_paragraph_is_as_high_as_it_says() {
        let mut canvas = Canvas::default();
        let block = Block {
            width: 100,
            line_height: 25,
            max_lines: 3,
        };
        for text in ["", "short", "one two three four five six seven eight nine"] {
            let height = canvas.paragraph_height(STYLE, block, text);
            assert_eq!(canvas.paragraph((0, 0), STYLE, block, text), height);
            assert!(height <= 75);
        }
    }
}

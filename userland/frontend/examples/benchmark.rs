//! Times the drawing, without a screen. Only the numbers from the handheld count (see CLAUDE.md).
#![expect(clippy::arithmetic_side_effects, reason = "a tool for developers")]

use std::time::Instant;

use rg_front::draw::area::{Area, SCREEN};
use rg_front::draw::canvas::Canvas;
use rg_front::draw::colour::{BACKGROUND, SOLID, colour};
use rg_front::draw::enlarge::Enlarger;
use rg_front::draw::picture::Picture;
use rg_front::draw::widgets::Focus;

fn main() {
    let mut canvas = Canvas::default();
    println!("{:<32}   first   usual slowest (ms)", "");
    for (name, width, height) in [
        ("enlarge Game Boy", 160, 144),
        ("enlarge Game Boy Advance", 240, 160),
        ("enlarge Super Nintendo", 256, 240),
        ("enlarge PlayStation, largest", 640, 480),
    ] {
        let picture = pattern(width, height);
        let mut enlarger = Enlarger::default();
        time(name, || {
            enlarger.fit((width, height), 4.0 / 3.0);
            enlarger.draw(picture.pixels(), &mut canvas);
        });
    }
    let tile = pattern(128, 128);
    time("a screen of box art", || tiles(&mut canvas, &tile));
    time("a screen of rows", || rows(&mut canvas));
}

/// The first time is apart, as it also draws the letters that later ones reuse.
fn time(name: &str, mut draw: impl FnMut()) {
    let mut times = [0.0; 61].map(|_: f64| {
        let start = Instant::now();
        draw();
        start.elapsed().as_secs_f64() * 1000.0
    });
    let [first, rest @ ..] = &mut times;
    rest.sort_unstable_by(f64::total_cmp);
    let [.., slowest] = rest;
    let slowest = *slowest;
    let usual = rest.get(30).copied().unwrap_or_default();
    println!("{name:<32} {first:>7.2} {usual:>7.2} {slowest:>7.2}");
}

/// Every pixel another colour, so that nothing is easier than in a real picture.
fn pattern(width: usize, height: usize) -> Picture {
    let next = |number: &u32| Some(number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let pixels = std::iter::successors(Some(1), next).map(|number| colour(number >> 8));
    Picture::new(width, pixels.take(width * height).collect())
        .unwrap_or_else(|| std::process::abort())
}

fn tiles(canvas: &mut Canvas, tile: &Picture) {
    canvas.fill(SCREEN, BACKGROUND, SOLID);
    for i in 0..15 {
        canvas.picture(tile, (20 + i % 5 * 138, 52 + i / 5 * 138), 8, 0);
    }
}

fn rows(canvas: &mut Canvas) {
    canvas.fill(SCREEN, BACKGROUND, SOLID);
    for i in 0..7 {
        let row = Area::new(20, 40 + i * 54, 680, 48);
        canvas.labelled_row(
            row,
            "Space for unpacked games",
            "4 GB, 1/8 of the card",
            Focus::Here,
        );
    }
    canvas.bottom_bar(&[("A", "Select"), ("B", "Back")], Some(72));
}

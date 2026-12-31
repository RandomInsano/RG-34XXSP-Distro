//! Times the drawing, without a screen, and a film if its file is named. Only the numbers from the handheld count (see CLAUDE.md).
#![expect(clippy::arithmetic_side_effects, reason = "a tool for developers")]

use std::time::{Duration, Instant};

use rg_front::consoles::{CONSOLES, Console};
use rg_front::draw::area::{Area, SCREEN};
use rg_front::draw::canvas::Canvas;
use rg_front::draw::colour::{BACKGROUND, SOLID, colour};
use rg_front::draw::consoles;
use rg_front::draw::enlarge::Enlarger;
use rg_front::draw::film::Film;
use rg_front::draw::motion::Pace;
use rg_front::draw::picture::Picture;
use rg_front::draw::screens::Painter;
use rg_front::draw::shelf::{Art, Shelf};
use rg_front::draw::widgets::{Focus, Gauges};
use rg_front::library::GameId;
use rg_front::menu::view::{
    Body, ConsoleCard, ConsoleFocus, ConsoleView, Header, HomeFocus, HomeView, ListRow, Row,
    RowsView, Side, Tile, VersionsView, View,
};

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
    if let Some(path) = std::env::args_os().nth(1) {
        film(&std::fs::read(path).unwrap_or_default());
    }
    let tile = pattern(128, 128);
    time("a screen of box art", || tiles(&mut canvas, &tile));
    let mut names = names(&tile);
    time("a screen of box art with names", || names(&mut canvas));
    let mut home = home(&tile);
    time("the home screen", || home(&mut canvas));
    time("a screen of rows", || rows(&mut canvas));
    let mut versions = versions();
    time("a game with 7,000 versions", || versions(&mut canvas));
    let mut change = change();
    time("one screen changing to another", || change(&mut canvas));
}

/// Every picture of a film for the start. Each has 33 ms.
fn film(file: &[u8]) {
    let (mut canvas, mut times) = (Canvas::default(), Vec::new());
    match Film::new(file) {
        Ok(mut film) => loop {
            let start = Instant::now();
            if !matches!(film.draw_next(canvas.pixels_mut()), Ok(true)) {
                break;
            }
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        },
        Err(error) => println!("{error}"),
    }
    let (sum, slowest) = (
        times.iter().sum::<f64>(),
        times.iter().copied().fold(0.0, f64::max),
    );
    let count = times.len();
    println!("a film of {count} pictures: {sum:.1} ms in all, the slowest {slowest:.2}");
}

/// A console's games, with the highlight on another one every 100 ms, painted every 10 ms.
fn names(cover: &Picture) -> impl FnMut(&mut Canvas) {
    let (mut painter, mut shelf) = (Painter::new(Pace::Moving), Shelf::default());
    let views = [11, 12, 13, 12].map(games);
    if let Body::Console(view) = &views[0].body {
        for tile in &view.games {
            shelf.put(Art::Cover(tile.game.clone()), Some(cover.clone()));
        }
    }
    let mut views = views.into_iter().cycle();
    let mut frames = 0_u32;
    let mut view = views.next();
    move |canvas| {
        frames += 1;
        if frames.is_multiple_of(10) {
            view = views.next();
        }
        if let Some(view) = &view {
            painter.paint(canvas, view, &shelf, Duration::from_millis(10) * frames);
        }
    }
}

/// All consoles below the recent games, with the highlight on another console every 100 ms, painted every 10 ms.
fn home(cover: &Picture) -> impl FnMut(&mut Canvas) {
    let (mut painter, mut shelf) = (Painter::new(Pace::Moving), Shelf::default());
    for console in &CONSOLES {
        shelf.put(Art::Console(console.id), consoles::picture(console.id));
    }
    let recent: Vec<_> = (0..20).map(tile).collect();
    for tile in &recent {
        shelf.put(Art::Cover(tile.game.clone()), Some(cover.clone()));
    }
    let views: Vec<_> = (0..CONSOLES.len())
        .map(|focus| home_view(&recent, focus))
        .collect();
    let mut views = views.into_iter().cycle();
    let mut view = views.next();
    let mut frames = 0_u32;
    move |canvas| {
        frames += 1;
        if frames.is_multiple_of(10) {
            view = views.next();
        }
        if let Some(view) = &view {
            painter.paint(canvas, view, &shelf, Duration::from_millis(10) * frames);
        }
    }
}

fn home_view(recent: &[Tile], focus: usize) -> View {
    let card = |console: &Console| ConsoleCard {
        id: console.id,
        name: console.name.to_owned(),
        count: "1,234 games".to_owned(),
    };
    let body = HomeView {
        recent: recent.to_vec(),
        consoles: CONSOLES.iter().map(card).collect(),
        focus: HomeFocus::Console(focus),
    };
    view(1, Body::Home(body))
}

fn tile(place: usize) -> Tile {
    Tile {
        game: GameId::new(&format!("snes/{place}")),
        title: format!("The Legend of the Long Name {place} - A Link to Two More Lines"),
        progress: None,
    }
}

fn games(focus: usize) -> View {
    View {
        depth: 2,
        place: "Super Nintendo".to_owned(),
        header: Header::default(),
        body: Body::Console(ConsoleView {
            recent: None,
            letters: vec!["All".to_owned()],
            letter: 0,
            count: "20 games".to_owned(),
            total: 20,
            first: 0,
            games: (0..20).map(tile).collect(),
            note: String::new(),
            focus: ConsoleFocus::Game(focus),
        }),
        hints: Vec::new(),
        battery: Some(72),
        signal: Some(3),
        is_linked: true,
        side: Side::default(),
        power: None,
    }
}

fn view(depth: usize, body: Body) -> View {
    View {
        depth,
        place: depth.to_string(),
        header: Header {
            title: format!("Screen {depth}"),
            ..Header::default()
        },
        body,
        hints: Vec::new(),
        battery: Some(72),
        signal: Some(3),
        is_linked: true,
        side: Side::default(),
        power: None,
    }
}

fn many_versions(first: usize, focus: usize) -> Body {
    let row = |place: usize| Row::new(format!("USA, hack {place}"), "Verified");
    Body::Versions(VersionsView {
        percent: 0,
        tabs: vec!["Releases 40".to_owned(), "Modified 7000".to_owned()],
        tab: 1,
        total: 7000,
        first,
        rows: (first..first + 30).map(row).collect(),
        focus,
        hidden: String::new(),
        notes: vec![("[!]".to_owned(), "Verified good dump".to_owned())],
    })
}

/// The focus goes down by one at every picture.
fn versions() -> impl FnMut(&mut Canvas) {
    let (mut painter, shelf) = (Painter::new(Pace::Moving), Shelf::default());
    let (mut focus, mut frames) = (3000, 0_u32);
    move |canvas| {
        focus += 1;
        let first = focus - 10;
        let view = view(4, many_versions(first, focus));
        painter.paint(canvas, &view, &shelf, Duration::from_millis(10) * frames);
        frames += 1;
    }
}

/// Two screens that take turns every 200 ms, painted every 10 ms, so that something always moves.
fn change() -> impl FnMut(&mut Canvas) {
    let row = |place: usize| ListRow::new(format!("Setting {place}"), "4 GB, 1/8 of the card");
    let screen = |depth| {
        let rows = RowsView {
            rows: (0..9).map(row).collect(),
            focus: depth,
            ..RowsView::default()
        };
        view(depth, Body::Rows(rows))
    };
    let screens = [screen(1), screen(2)];
    let (mut painter, shelf) = (Painter::new(Pace::Moving), Shelf::default());
    let mut frames = 0_u32;
    move |canvas| {
        let [one, other] = &screens;
        let is_first = (frames / 20).is_multiple_of(2);
        let view = if is_first { one } else { other };
        let now = Duration::from_millis(10) * frames;
        painter.paint(canvas, view, &shelf, now);
        frames += 1;
    }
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
    canvas.bottom_bar(
        &[("A", "Select"), ("B", "Back")],
        Gauges {
            battery: Some(72),
            signal: Some(3),
            is_linked: true,
        },
    );
}

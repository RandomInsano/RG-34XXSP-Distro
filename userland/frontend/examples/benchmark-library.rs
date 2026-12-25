//! Times the menus with a real card's list of games: `benchmark-library .library [KEY...]`. Each key is pressed, and then
//! the screen is described, as the program does. Only the numbers from the handheld count (see CLAUDE.md).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use rg_front::key::Key;
use rg_front::library::build::build;
use rg_front::library::index::parse;
use rg_front::menu::Menus;
use rg_front::menu::request::{Contents, Event, Storage};
use rg_front::saves::Saves;
use rg_front::settings::Settings;

fn time<T>(name: &str, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = work();
    let took = start.elapsed().as_secs_f64() * 1000.0;
    println!("{name:<40} {took:>9.2} ms");
    result
}

fn main() {
    let mut words = std::env::args().skip(1);
    let list = words.next().unwrap_or_default();
    let text = time("read", || std::fs::read_to_string(list).unwrap_or_default());
    let found = time("parse", || parse(&text));
    println!("{} files", found.len());
    let library = time("build", || Arc::new(build(found)));
    let mut menus = Menus::new(HashSet::new());
    menus.handle(Event::Settings(Some(Settings::default())));
    let contents = Contents {
        library,
        storage: Storage::default(),
        saves: Saves::new(),
    };
    time("show", || menus.handle(Event::Library(Box::new(contents))));
    menus.handle(Event::LibraryIsComplete);
    time("first screen", || menus.view());
    for word in words {
        let Ok(key) = word.parse::<Key>() else {
            println!("{word} is no key");
            continue;
        };
        time(&format!("press {word}"), || menus.press(key));
        let view = time("    view", || menus.view());
        println!("    {}", view.place);
    }
}

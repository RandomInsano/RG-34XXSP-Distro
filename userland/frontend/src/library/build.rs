//! From files to games: an archive is one game with all its versions, and loose files with the same title belong
//! together.

use std::collections::HashMap;
use std::mem;
use std::panic::resume_unwind;
use std::thread;

use super::index::{Content, FoundFile, Member};
use super::{Game, GameId, Initial, Library, Source, Version};
use crate::archive::base_name;
use crate::consoles::Console;
use crate::names::{self, Title};
use crate::text::{self, NaturalKey};

/// How many parts of the work are done at the same time. The handheld has four cores; one is left for the screen.
const PARTS: usize = 3;

/// A file's name without its folder and ending.
pub(super) fn stem(path: &str) -> &str {
    let name = base_name(path);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// Turns a name into one that a FAT32 folder can have.
fn folder_name(name: &str) -> String {
    let is_refused = |letter: char| letter.is_control() || "\\/:*?\"<>|".contains(letter);
    let safe = name.replace(is_refused, "_");
    let safe = safe.trim_end_matches(['.', ' ']);
    if safe.is_empty() || safe.starts_with('.') {
        format!("_{safe}")
    } else {
        safe.to_owned()
    }
}

/// One disc or cartridge.
struct Piece {
    console: &'static Console,
    /// Pieces with the same are the same game.
    sorted_by: String,
    title: String,
    version: String,
    disc: Option<u8>,
    source: Source,
}

/// Speedruns by the name of the game's file: its path without the ending, without regard to capitals.
type Movies = HashMap<String, String>;

fn without_ending(path: &str) -> String {
    let (name, _) = path.rsplit_once('.').unwrap_or((path, ""));
    name.to_lowercase()
}

fn pieces(file: FoundFile, movies: &Movies) -> Vec<Piece> {
    let movie = (!movies.is_empty()).then(|| movies.get(&without_ending(&file.path)));
    let movie = movie.flatten();
    let own_name = stem(&file.path);
    let title = names::read_title(own_name);
    let members = match &file.content {
        Content::Game => return vec![piece((&file, movie), &title, own_name, None)],
        Content::Movie => return Vec::new(),
        Content::Archive(members) => members,
    };
    let is_alone = members.len() == 1;
    let named = |member: &Member| {
        // A single file without tags gets those of its archive.
        let has_tags = member.name.contains(['(', '[']);
        let name = if is_alone && !has_tags {
            own_name
        } else {
            stem(&member.name)
        };
        piece((&file, movie), &title, name, Some(member.clone()))
    };
    members.iter().map(named).collect()
}

fn piece(
    (file, movie): (&FoundFile, Option<&String>),
    title: &Title,
    name: &str,
    member: Option<Member>,
) -> Piece {
    let (without_disc, disc) = names::without_disc(name);
    Piece {
        console: file.console,
        sorted_by: title.sorted_by.to_lowercase(),
        title: title.shown.clone(),
        version: folder_name(&without_disc),
        disc,
        source: Source {
            path: file.path.clone(),
            file_size: file.size,
            member,
            movie: movie.cloned(),
        },
    }
}

/// Puts the games of these files in order.
#[must_use]
pub fn build(found: Vec<FoundFile>) -> Library {
    let movies = found.iter().filter(|file| file.content == Content::Movie);
    let movies = movies.map(|file| (without_ending(&file.path), file.path.clone()));
    let movies: Movies = movies.collect();
    let mut pieces = in_parts(found, |files| {
        let pieces = files.into_iter().flat_map(|file| pieces(file, &movies));
        let mut pieces: Vec<_> = pieces.map(|piece| (sort_key(&piece), piece)).collect();
        pieces.sort_by(|(one, _), (other, _)| one.cmp(other));
        pieces
    });
    // Each part is in order already, which makes this quick.
    pieces.sort_by(|(one, _), (other, _)| one.cmp(other));
    let pieces: Vec<_> = pieces.into_iter().map(|(_, piece)| piece).collect();
    let is_same_game = |one: &Piece, other: &Piece| {
        one.console.id == other.console.id && one.sorted_by == other.sorted_by
    };
    let same = pieces.chunk_by(is_same_game).collect();
    Library::new(in_parts(same, |same| {
        let games = same.into_iter().filter_map(game);
        let with_title = games.map(|game| (format!(" {} ", text::plain(&game.title)), game));
        with_title.map(|(title, game)| (game, title)).collect()
    }))
}

type SortKey = (usize, (NaturalKey, String), String, Option<u8>);

fn sort_key(piece: &Piece) -> SortKey {
    let title = (NaturalKey::new(&piece.sorted_by), piece.sorted_by.clone());
    let version = piece.version.clone();
    (piece.console.place(), title, version, piece.disc)
}

/// Does the work for equal parts of the items at the same time, and puts the results in the same order. A card with
/// 60,000 games takes seconds otherwise.
fn in_parts<T: Send, R: Send>(mut items: Vec<T>, work: impl Fn(Vec<T>) -> Vec<R> + Sync) -> Vec<R> {
    let size = items.len().div_ceil(PARTS).max(1);
    let work = &work;
    thread::scope(|scope| {
        let mut parts = Vec::new();
        while !items.is_empty() {
            let rest = items.split_off(size.min(items.len()));
            let part = mem::replace(&mut items, rest);
            parts.push(scope.spawn(move || work(part)));
        }
        let results = parts.into_iter().map(|part| match part.join() {
            Ok(result) => result,
            Err(panic) => resume_unwind(panic),
        });
        results.flatten().collect()
    })
}

fn game(pieces: &[Piece]) -> Option<Game> {
    let first = pieces.first()?;
    let versions = pieces.chunk_by(|one, other| one.version == other.version);
    let has_others = pieces.iter().any(|piece| piece.version != first.version);
    Some(Game {
        id: GameId(format!(
            "{}/{}",
            first.console.id,
            folder_name(&first.title)
        )),
        title: first.title.clone(),
        initial: Initial::of(&first.sorted_by),
        console: first.console,
        versions: versions
            .filter_map(|pieces| {
                let own_title = pieces.first().filter(|_| has_others).and_then(own_title);
                version(pieces, own_title)
            })
            .collect(),
    })
}

/// The title of a version that is not called like its game.
fn own_title(piece: &Piece) -> Option<String> {
    // Most are called like it, and a card has 100,000 versions.
    let rest = piece.version.strip_prefix(&*piece.title);
    if rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(" (")) {
        return None;
    }
    let title = names::read_title(&piece.version);
    let is_other = folder_name(&piece.sorted_by) != folder_name(&title.sorted_by.to_lowercase());
    is_other.then_some(title.shown)
}

fn version(pieces: &[Piece], own_title: Option<String>) -> Option<Version> {
    let name = pieces.first()?.version.clone();
    // The same disc twice: take the first.
    let discs = pieces.chunk_by(|one, other| one.disc == other.disc);
    Some(Version {
        traits: names::read_version(&name, own_title),
        name,
        discs: discs
            .filter_map(|same| same.first().map(|piece| piece.source.clone()))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_suit_the_card() {
        for (name, folder) in [
            ("What?: A/B", "What__ A_B"),
            ("Dots...", "Dots"),
            (".hidden", "_.hidden"),
            ("..", "_"),
        ] {
            assert_eq!(folder_name(name), folder);
        }
    }

    #[test]
    fn hacks_go_by_their_own_names() {
        let index = "library 1\n\
            F\tsnes\t9\t1\troms/snes/What?, The.7z\n\
            M\t5\t5\t0\tEvil Maze, The by Someone (W1 Hack).sfc\n\
            M\t5\t5\t0\tWhat_, The (J).sfc\n\
            M\t5\t5\t0\tWhat Now (E).sfc\n";
        let library = build(crate::library::index::parse(index));
        let versions = library.games()[0].versions.iter();
        let labels: Vec<_> = versions.map(|version| &*version.traits.label).collect();
        let hack = "Evil Maze, The by Someone, hack";
        assert_eq!(labels, [hack, "What Now, Europe", "Japan"]);
    }

    #[test]
    fn files_come_together_as_games() {
        let index = "library 1\n\
            F\tpsx\t1\t1\troms/psx/Trip (USA) (Disc 2).cue\n\
            F\tpsx\t1\t1\troms/psx/Trip (USA) (Disc 1).cue\n\
            F\tpsx\t1\t1\troms/psx/more/Trip (USA) (Disc 1).cue\n\
            F\tgb\t9\t1\troms/gb/Zed, The (U).zip\n\
            M\t5\t5\t0\tzed.gb\n\
            F\tgb\t9\t1\troms/gb/Ape.7z\n\
            M\t5\t5\t0\tApe (U) [!].gb\n\
            M\t5\t10\t0\tApe (J).gb\n\
            F\tgb\t9\t1\troms/gb/Damaged.7z\n";
        let library = build(crate::library::index::parse(index));
        let ids: Vec<_> = library
            .games()
            .iter()
            .map(|game| game.id.as_str())
            .collect();
        assert_eq!(ids, ["gb/Ape", "gb/The Zed", "psx/Trip"]);
        let [ape, zed, trip] = library.games() else {
            panic!("three games");
        };
        assert_eq!(ape.versions.len(), 2);
        assert_eq!(zed.versions[0].traits.region, "USA");
        assert_eq!(zed.initial, Initial::Letter('Z'));
        assert_eq!(trip.versions.len(), 1);
        assert_eq!(trip.versions[0].discs.len(), 2);
        assert!(trip.versions[0].discs[0].path.contains("Disc 1"));
    }

    #[test]
    fn a_speedrun_belongs_to_the_file_beside_it_with_its_name() {
        let index = "library 1\n\
            F\tsnes\t9\t1\troms/snes/Ape.7z\n\
            M\t5\t5\t0\tApe (U) [!].sfc\n\
            M\t5\t10\t0\tApe (J).sfc\n\
            F\tsnes\t9\t1\troms/snes/APE.SMV\n\
            F\tsnes\t9\t1\troms/snes/Bee.sfc\n\
            F\tsnes\t9\t1\troms/snes/more/Bee.smv\n\
            F\tsnes\t9\t1\troms/snes/Nobody.smv\n";
        let library = build(crate::library::index::parse(index));
        let [ape, bee] = library.games() else {
            panic!("two games");
        };
        for version in &ape.versions {
            assert_eq!(version.discs[0].movie.as_deref(), Some("roms/snes/APE.SMV"));
        }
        assert_eq!(bee.versions[0].discs[0].movie, None);
    }
}

//! From files to games: an archive is one game with all its versions, and loose files with the same title belong
//! together.

use super::index::{Content, FoundFile, Member};
use super::{Game, GameId, Initial, Library, Source, Version};
use crate::archive::base_name;
use crate::consoles::Console;
use crate::names::{self, Title};
use crate::text::NaturalKey;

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

fn pieces(file: FoundFile) -> Vec<Piece> {
    let own_name = stem(&file.path);
    let title = names::read(own_name).title;
    let members = match &file.content {
        Content::Game => return vec![piece(&file, &title, own_name, None)],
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
        piece(&file, &title, name, Some(member.clone()))
    };
    members.iter().map(named).collect()
}

fn piece(file: &FoundFile, title: &Title, name: &str, member: Option<Member>) -> Piece {
    let name = names::read(name);
    Piece {
        console: file.console,
        sorted_by: title.sorted_by.to_lowercase(),
        title: title.shown.clone(),
        version: folder_name(&name.without_disc),
        disc: name.disc,
        source: Source {
            path: file.path.clone(),
            file_size: file.size,
            member,
        },
    }
}

/// Puts the games of these files in order.
#[must_use]
pub fn build(found: Vec<FoundFile>) -> Library {
    let mut pieces: Vec<_> = found.into_iter().flat_map(pieces).collect();
    pieces.sort_by_cached_key(|piece| {
        let Piece {
            sorted_by,
            version,
            disc,
            ..
        } = piece;
        let title = (NaturalKey::new(sorted_by), sorted_by.clone());
        (piece.console.place(), title, version.clone(), *disc)
    });
    let is_same_game = |one: &Piece, other: &Piece| {
        one.console == other.console && one.sorted_by == other.sorted_by
    };
    let games = pieces.chunk_by(is_same_game).filter_map(game);
    Library::new(games.collect())
}

fn game(pieces: &[Piece]) -> Option<Game> {
    let first = pieces.first()?;
    let versions = pieces.chunk_by(|one, other| one.version == other.version);
    Some(Game {
        id: GameId(format!(
            "{}/{}",
            first.console.id,
            folder_name(&first.title)
        )),
        title: first.title.clone(),
        initial: Initial::of(&first.sorted_by),
        console: first.console,
        versions: versions.filter_map(version).collect(),
    })
}

fn version(pieces: &[Piece]) -> Option<Version> {
    let name = pieces.first()?.version.clone();
    // The same disc twice: take the first.
    let discs = pieces.chunk_by(|one, other| one.disc == other.disc);
    Some(Version {
        traits: names::read_traits(&name),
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
}

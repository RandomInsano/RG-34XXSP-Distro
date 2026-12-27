//! The languages the user reads, for every console.

use super::page::{Cursor, Page, Pressed, Step, hint};
use super::view::{Body, ListRow, Look, Row, RowsView};
use super::world::World;
use crate::key::Key;
use crate::library::choice::languages_of;
use crate::names::language::Language;
use crate::text;

#[derive(Clone, Debug)]
pub(crate) struct LanguagesPage {
    /// All languages, then each that games are in, with how many.
    rows: Vec<(Option<Language>, usize)>,
    cursor: Cursor,
}

impl LanguagesPage {
    pub(crate) fn new(world: &World) -> Self {
        let chosen = &world.preferences.languages;
        let games = world.library.games();
        let mut counts: Vec<_> = Language::all()
            .map(|language| (language, 0_usize))
            .collect();
        for game in games {
            let languages = languages_of(game, &world.preferences);
            for (language, count) in &mut counts {
                *count = count.saturating_add(usize::from(languages.contains(*language)));
            }
        }
        counts.retain(|(language, count)| *count > 0 || chosen.contains(language));
        let counts = counts.into_iter().map(|(one, count)| (Some(one), count));
        let rows: Vec<_> = [(None, games.len())].into_iter().chain(counts).collect();
        let first = chosen.first().copied();
        let place = rows.iter().position(|(language, _)| *language == first);
        Self {
            rows,
            cursor: Cursor(place.unwrap_or_default()),
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let language = match self.cursor.press(key, self.rows.len()) {
            Pressed::Back => return Step::Back,
            Pressed::Chosen(place) => self.rows.get(place).and_then(|(language, _)| *language),
            Pressed::Other(Key::X) => None,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
        };
        world.prefer(|preferences| toggle(&mut preferences.languages, language));
        Step::Stay
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let chosen = &world.preferences.languages;
        let row = |(language, count): &(Option<Language>, usize)| ListRow {
            row: Row::new(
                language.map_or("All languages", Language::name),
                text::games(*count),
            ),
            look: look(*language, chosen),
            ..ListRow::default()
        };
        let focus = self.cursor.within(self.rows.len());
        let effect = match self.rows.get(focus) {
            Some((Some(language), _)) if chosen.contains(language) => "Clear",
            Some((Some(_), _)) => "Select",
            Some((None, _)) | None => "Show all",
        };
        let mut hints = vec![hint("A", effect), hint("B", "Done")];
        if !chosen.is_empty() {
            hints.push(hint("X", "Clear all"));
        }
        Page {
            title: "Languages I read".to_owned(),
            aside: Some("For every console".to_owned()),
            body: Body::Rows(RowsView {
                rows: self.rows.iter().map(row).collect(),
                focus,
                ..RowsView::default()
            }),
            hints,
        }
    }
}

/// No language stands for all of them.
fn look(language: Option<Language>, chosen: &[Language]) -> Look {
    if language.map_or(chosen.is_empty(), |language| chosen.contains(&language)) {
        Look::On
    } else {
        Look::Off
    }
}

/// The first language chosen is the preferred one when a game has several.
fn toggle(chosen: &mut Vec<Language>, language: Option<Language>) {
    let Some(language) = language else {
        chosen.clear();
        return;
    };
    let count = chosen.len();
    chosen.retain(|other| *other != language);
    if chosen.len() == count {
        chosen.push(language);
    }
}

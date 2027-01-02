//! Coming back to the same place after the handheld was switched off, and going on with unpacking. What that takes is
//! kept with the settings, and read only once: if it leads to something that goes wrong, the next start is as usual.

use super::Screen;
use super::console::ConsolePage;
use super::game::GamePage;
use super::home::Home;
use super::search::Search;
use super::settings::SettingsPage;
use super::storage::StoragePage;
use super::unpacking::Want;
use super::world::World;
use crate::library::GameId;
use crate::settings::{Settings, Topic};

const PLAY: &str = "play";
/// The most screens to open again. There is no way to that many.
const SCREENS_MAX: usize = 8;

/// What to go back to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Resume {
    screens: Vec<String>,
    /// A game that was played, with its disc.
    play: Option<(u8, GameId)>,
    /// Discs that were being unpacked, with the name of the version.
    unpack: Vec<(GameId, u8, String)>,
}

/// Which screens are open. Those that only make sense for a moment, such as a question, are left out.
fn kept(screen: &Screen) -> Option<String> {
    match screen {
        Screen::Home(home) => Some(home.kept()),
        Screen::Console(page) => Some(page.kept()),
        Screen::Game(page) => Some(format!("game {}", page.game)),
        Screen::Search(_) => Some("search".to_owned()),
        Screen::Storage(_) => Some("storage".to_owned()),
        Screen::Settings(_) => Some("settings".to_owned()),
        Screen::Versions(_)
        | Screen::Discs(_)
        | Screen::Saves(_)
        | Screen::DeleteSave(_)
        | Screen::Emulators(_)
        | Screen::EmulatorScope(_)
        | Screen::Remove(_)
        | Screen::Room(_)
        | Screen::Swap(_)
        | Screen::Short(_)
        | Screen::Sizes(_)
        | Screen::Languages(_)
        | Screen::Clock(_)
        | Screen::Zones(_)
        | Screen::About(_)
        | Screen::Wifi(_)
        | Screen::Typing(_)
        | Screen::WifiFailed(_)
        | Screen::ForgetWifi(_)
        | Screen::Bluetooth(_)
        | Screen::Device(_)
        | Screen::AskDevice(_) => None,
    }
}

fn open(text: &str, world: &World) -> Option<Screen> {
    let (kind, rest) = text.split_once(' ').unwrap_or((text, ""));
    match kind {
        "home" => Some(Screen::Home(Home::from_kept(rest))),
        "console" => ConsolePage::from_kept(rest).map(Screen::Console),
        "game" => {
            let game = world.game(&GameId::new(rest))?;
            Some(Screen::Game(GamePage::new(&game.id)))
        }
        "search" => Some(Screen::Search(Search::default())),
        "storage" => Some(Screen::Storage(StoragePage::default())),
        "settings" => Some(Screen::Settings(SettingsPage::default())),
        _ => None,
    }
}

impl Resume {
    /// Remembers what goes on. `screens` is empty to start on the home screen.
    pub(crate) fn of(world: &World, screens: &[Screen], play: Option<(u8, GameId)>) -> Self {
        let jobs = world.jobs.iter().map(|job| &job.want);
        Self {
            screens: screens.iter().filter_map(kept).collect(),
            play,
            unpack: jobs
                .map(|want| (want.game.clone(), want.disc, want.version.clone()))
                .collect(),
        }
    }

    pub(crate) fn store(&self, settings: &mut Settings) {
        settings.clear(Topic::Resume);
        settings.clear(Topic::Unpacking);
        for (place, screen) in self.screens.iter().enumerate() {
            settings.set(Topic::Resume, &place.to_string(), screen);
        }
        if let Some((disc, game)) = &self.play {
            settings.set(Topic::Resume, PLAY, &format!("{disc} {game}"));
        }
        for (game, disc, version) in &self.unpack {
            let value = format!("{disc} {version}");
            settings.set(Topic::Unpacking, game.as_str(), &value);
        }
    }

    /// Takes it out of the settings.
    pub(crate) fn take(settings: &mut Settings) -> Self {
        let numbered = |text: &str| {
            let (number, rest) = text.split_once(' ')?;
            Some((number.parse().ok()?, rest.to_owned()))
        };
        let screens = (0..SCREENS_MAX).map_while(|place| {
            let screen = settings.get(Topic::Resume, &place.to_string());
            screen.map(str::to_owned)
        });
        let play = settings.get(Topic::Resume, PLAY).and_then(numbered);
        let unpack = settings.all(Topic::Unpacking).filter_map(|(game, value)| {
            let (disc, version) = numbered(value)?;
            Some((GameId::new(game), disc, version))
        });
        let resume = Self {
            screens: screens.collect(),
            play: play.map(|(disc, game)| (disc, GameId::new(&game))),
            unpack: unpack.collect(),
        };
        settings.clear(Topic::Resume);
        settings.clear(Topic::Unpacking);
        resume
    }

    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether every game in it is there. If not, it may still be found.
    pub(crate) fn is_possible(&self, world: &World) -> bool {
        let games = self.unpack.iter().map(|(game, ..)| game);
        let mut games = games.chain(self.play.iter().map(|(_, game)| game));
        let named = self
            .screens
            .iter()
            .filter_map(|screen| screen.strip_prefix("game "));
        games.all(|game| world.game(game).is_some())
            && named
                .into_iter()
                .all(|game| world.game(&GameId::new(game)).is_some())
    }

    /// Goes on with everything, as far as that is possible. Gives the screens to open, if there are any.
    pub(crate) fn go_on(self, world: &mut World) -> Option<Vec<Screen>> {
        let screens = self.screens.iter();
        let mut screens: Vec<_> = screens.map_while(|screen| open(screen, world)).collect();
        if !matches!(screens.first(), Some(Screen::Home(_))) {
            screens.clear();
        }
        unpack(self.unpack, world);
        if let Some((disc, id)) = self.play {
            let library = world.library.clone();
            let save = library
                .game(&id)
                .and_then(|game| world.saves_of(game).next().cloned());
            // Without the save it would start from the beginning, which nobody wants to find out later.
            if let Some(save) = save {
                world.play_paused(&id, disc, &save);
            }
        }
        (!screens.is_empty()).then_some(screens)
    }
}

fn unpack(games: Vec<(GameId, u8, String)>, world: &mut World) {
    for (game, disc, version) in games {
        let is_known = world
            .game(&game)
            .is_some_and(|game| game.version_named(&version).is_some());
        let want = Want {
            game,
            version,
            disc,
            save: None,
        };
        // Room was made for it before. If there is none now, that takes a question, which nobody asked for.
        let plan = world.plan(&want);
        if is_known && plan.fits && plan.games.is_empty() {
            world.unpack(want);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::request::Event;
    use super::super::try_out::TryOut;
    use super::*;
    use crate::key::Key;
    use crate::power::Off;

    /// The same games on a handheld that starts with these settings.
    fn next_start(text: &str) -> TryOut {
        let mut menus = TryOut::new(1000, &[]);
        let settings = Settings::parse(text);
        let library = menus.menus.world.library.clone();
        let storage = menus.menus.world.storage.clone();
        menus.menus.handle(Event::Settings(Some(settings)));
        let contents = super::super::request::Contents {
            library,
            storage,
            saves: menus.menus.world.saves.clone(),
        };
        menus.menus.handle(Event::Library(Box::new(contents)));
        menus.press("");
        menus
    }

    fn choose(menus: &mut TryOut, keys: &str) -> (String, Option<Off>) {
        menus.press(keys);
        (menus.menus.world.settings.to_text(), menus.off())
    }

    #[test]
    fn hibernating_comes_back_to_the_same_screen_once() {
        let mut menus = TryOut::new(1000, &[]);
        let (text, off) = choose(&mut menus, "DOWN A RIGHT A POWER A");
        assert_eq!(off, Some(Off::Hibernate));
        let mut again = next_start(&text);
        again.shows(&["Beta | USA", "> Unpack"]);
        again.press("B").shows(&[">Beta;"]);
        let text = again.menus.world.settings.to_text();
        next_start(&text).shows(&["Consoles |"]);
    }

    #[test]
    fn unpacking_goes_on_after_shutting_down_but_the_screen_does_not_come_back() {
        let mut menus = TryOut::new(1000, &[]);
        let (text, off) = choose(&mut menus, "DOWN A A A POWER DOWN A");
        assert_eq!(off, Some(Off::ShutDown));
        let mut again = next_start(&text);
        again.shows(&["Recent |", ">Alpha;"]);
        assert_eq!(again.asked(), ["unpack snes/Alpha Alpha (U) [!] disc 1"]);
    }

    #[test]
    fn a_game_waits_in_its_pause_menu() {
        let mut menus = TryOut::new(1000, &[("snes/Alpha", 1, 30)]);
        let save = "0004-d1-1798122600-snes9x2010.auto.state";
        menus.with_saves("snes/Alpha", "Alpha (U) [!]", &[save]);
        let mut settings = Settings::parse("resume\tplay\t1 snes/Alpha\n");
        Resume::take(&mut settings).go_on(&mut menus.menus.world);
        let asked = menus.press("").asked();
        assert!(asked.concat().ends_with(" paused"), "{asked:?}");
    }

    #[test]
    fn a_game_goes_on_from_its_newest_save_or_not_at_all() {
        let line = "resume\t0\thome\nresume\t1\tgame nes/Contra\nresume\tplay\t1 nes/Contra\n";
        let mut menus = next_start(line);
        assert!(menus.asked().is_empty());
        menus.shows(&["Contra | USA"]);
    }

    #[test]
    fn nonsense_is_harmless() {
        for text in [
            "resume\t0\tgame x\n",
            "resume\t0\thome x y\nresume\t1\tconsole\n",
            "unpacking\tx\ty\n",
        ] {
            next_start(text).shows(&["Consoles |"]);
        }
        let mut menus = TryOut::new(1000, &[]);
        menus.press("POWER").menus.press(Key::B);
        assert_eq!(menus.off(), None);
    }
}

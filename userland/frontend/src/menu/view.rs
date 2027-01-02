//! What a screen shows, as plain data: the menus make it, `draw` paints it, and tests read it.

use std::fmt;
use std::path::PathBuf;

use crate::copies::Finding;
use crate::library::GameId;
use crate::power::PowerView;

/// Everything on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// Names the screen. A list starts at its top again when this changes.
    pub place: String,
    /// The line at the top.
    pub header: Header,
    /// The rest.
    pub body: Body,
    /// What the buttons do, for the bar at the bottom.
    pub hints: Vec<Hint>,
    /// The battery's level in percent, if there is one.
    pub battery: Option<u8>,
    /// How strong the Wi-Fi network in use is, from 1 to 4.
    pub signal: Option<u8>,
    /// Whether anything is connected over Bluetooth.
    pub is_linked: bool,
    /// How many screens Back leads through, and this one.
    pub depth: usize,
    /// Where it comes from, if the one before was as far in.
    pub side: Side,
    /// The power menu, while it is open.
    pub power: Option<PowerView>,
}

/// The line at the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    /// Which screen this is.
    pub title: String,
    /// What goes on in the background, or more about the screen.
    pub aside: String,
    /// The colour of `aside`.
    pub tone: Tone,
    /// How full the space for unpacked games is.
    pub space: String,
}

/// How much a text stands out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// Not at all.
    #[default]
    Quiet,
    /// Good news.
    News,
    /// Something went wrong.
    Trouble,
}

/// Where another screen that is no further in comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// It is before this one.
    Left,
    /// It comes after this one.
    #[default]
    Right,
}

/// What a button does here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    /// The name on the button.
    pub button: &'static str,
    /// What it does.
    pub effect: String,
}

/// What is between the top and the bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// Recent games and the consoles.
    Home(HomeView),
    /// The games of a console.
    Console(ConsoleView),
    /// One game.
    Game(GameView),
    /// The versions of a game.
    Versions(VersionsView),
    /// A question with its answers.
    Ask(AskView),
    /// The save states of a game.
    Saves(SavesView),
    /// A list, such as the settings.
    Rows(RowsView),
    /// Search.
    Search(SearchView),
    /// The Wi-Fi networks.
    Networks(NetworksView),
    /// A keyboard.
    Typing(TypingView),
    /// Rows to read under headings.
    Facts(Vec<(&'static str, Vec<Row>)>),
    /// Only a text.
    Text(String),
    /// A text with ways to do what it says.
    Ways(WaysView),
    /// A few things to choose from, with much to say about each.
    Cards(CardsView),
    /// Something to wait for.
    Waiting(WaitingView),
}

/// A text with ways to do what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaysView {
    /// What to do.
    pub text: String,
    /// Who it is for, and how to do it.
    pub ways: Vec<(&'static str, &'static str)>,
    /// What to do after that.
    pub then: &'static str,
}

/// A few things to choose from, with much to say about each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardsView {
    /// The things, and what there is to say.
    pub cards: Vec<(Row, &'static str)>,
    /// The one the buttons act on.
    pub focus: usize,
    /// Said below them.
    pub note: &'static str,
}

/// Something to wait for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingView {
    /// What to do meanwhile.
    pub text: &'static str,
    /// The part that is done, in percent.
    pub percent: u8,
}

/// A game's box art, or its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    /// The game.
    pub game: GameId,
    /// Its name.
    pub title: String,
    /// How much of it is unpacked, in percent, while that goes on.
    pub progress: Option<u8>,
}

/// Which part of the home screen the buttons act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeFocus {
    /// This one of the recent games.
    Recent(usize),
    /// This one of the consoles.
    Console(usize),
}

/// A console on the home screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleCard {
    /// What its picture is found by.
    pub id: &'static str,
    /// Its name.
    pub name: String,
    /// How many games it has.
    pub count: String,
}

/// Recent games and the consoles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeView {
    /// The recent games.
    pub recent: Vec<Tile>,
    /// The consoles that have games.
    pub consoles: Vec<ConsoleCard>,
    /// What the buttons act on.
    pub focus: HomeFocus,
}

/// Which part of a console's screen the buttons act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleFocus {
    /// Nothing: there are no games to show.
    Nothing,
    /// This one of the recent games.
    Recent(usize),
    /// This one of the letters.
    Letter(usize),
    /// This one of all the games.
    Game(usize),
}

/// The games of a console.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleView {
    /// Its recent games, if it has any. The list is empty when none start with the letter.
    pub recent: Option<Vec<Tile>>,
    /// How many games there are.
    pub count: String,
    /// All, and the letters that games start with.
    pub letters: Vec<String>,
    /// The letter that is chosen.
    pub letter: usize,
    /// The number of games in the list.
    pub total: usize,
    /// The place in the list of the first of `games`.
    pub first: usize,
    /// The part of the list that may be seen.
    pub games: Vec<Tile>,
    /// Said in place of the games when there are none.
    pub note: String,
    /// What the buttons act on.
    pub focus: ConsoleFocus,
}

/// Something that can be chosen, with a value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// What it is.
    pub label: String,
    /// What it is set to, or more about it.
    pub value: String,
}

impl Row {
    /// A row with this label and value.
    #[must_use]
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        let (label, value) = (label.into(), value.into());
        Self { label, value }
    }
}

/// How far unpacking is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// What is being done, with the percentage.
    pub what: String,
    /// How long it will still take.
    pub left: String,
    /// The part that is done, in percent.
    pub percent: u8,
}

/// Whether a game is a known copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyView {
    /// It is being read, and this many percent of it have been.
    Checking(u8),
    /// It was looked up.
    Is(Finding),
}

impl CopyView {
    /// The same with the longest text it can have.
    #[must_use]
    pub const fn at_its_widest(self) -> Self {
        match self {
            Self::Checking(_) => Self::Checking(100),
            Self::Is(copy) => Self::Is(copy),
        }
    }

    /// How it is said to the user.
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::Checking(percent) => format!("Checking locally… {percent}%"),
            Self::Is(copy) => copy.text().to_owned(),
        }
    }
}

/// One game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameView {
    /// The game.
    pub tile: Tile,
    /// The version that is used.
    pub version: String,
    /// Whether it is a known copy, if that can be said.
    pub copy: Option<CopyView>,
    /// What went wrong, and what to do about it.
    pub problem: Option<(String, String)>,
    /// How far unpacking is.
    pub progress: Option<Progress>,
    /// What can be done.
    pub rows: Vec<Row>,
    /// The row the buttons act on.
    pub focus: usize,
    /// What unpacking will do to other games.
    pub room: String,
    /// Whether it can be played now.
    pub is_ready: bool,
}

/// The versions of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionsView {
    /// How much is unpacked, in percent.
    pub percent: u8,
    /// The kinds of version there are, with how many.
    pub tabs: Vec<String>,
    /// The kind that is shown.
    pub tab: usize,
    /// How many versions of that kind there are.
    pub total: usize,
    /// The place among them of the first of `rows`.
    pub first: usize,
    /// Those that may be seen.
    pub rows: Vec<Row>,
    /// The version the buttons act on.
    pub focus: usize,
    /// How many versions the settings hide.
    pub hidden: String,
    /// The tags in that version's name, and what they mean.
    pub notes: Vec<(String, String)>,
}

/// A question with its answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskView {
    /// The question.
    pub title: String,
    /// What each answer leads to.
    pub text: String,
    /// The answers.
    pub rows: Vec<Row>,
    /// The answer the buttons act on.
    pub focus: usize,
}

/// The save states of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavesView {
    /// When each was made, and more about it.
    pub rows: Vec<Row>,
    /// The save the buttons act on.
    pub focus: usize,
    /// The picture made with it.
    pub picture: Option<PathBuf>,
    /// Width of the console's picture divided by the height, in thousandths.
    pub shape: u32,
    /// What it takes to continue from it.
    pub note: String,
    /// What that will do to other games.
    pub room: String,
}

/// How a row in a list looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// Something to open or change.
    #[default]
    Plain,
    /// A choice that is not made.
    Off,
    /// A choice that is made.
    On,
}

/// What goes on with a row in a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stir {
    /// Nothing.
    #[default]
    Calm,
    /// It takes a while.
    Busy,
    /// It went wrong.
    Trouble,
}

/// A row in a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListRow {
    /// Its texts.
    pub row: Row,
    /// The heading above it.
    pub group: &'static str,
    /// How it looks.
    pub look: Look,
    /// What goes on with it.
    pub stir: Stir,
}

impl ListRow {
    /// An ordinary row.
    #[must_use]
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            row: Row::new(label, value),
            ..Self::default()
        }
    }
}

/// How full something is, in thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    /// The part that is taken.
    pub used: u32,
    /// Where in it the part of what the buttons act on begins: games lie there as in the list.
    pub from: u32,
    /// How long that part is.
    pub lit: u32,
}

/// Which rows of a list go and which stay. Those that go come first, and a line is between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sides {
    /// This many rows come before all of that.
    pub before: usize,
    /// This many go.
    pub going: usize,
}

/// A list, such as the settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowsView {
    /// How full something is, above the list.
    pub bar: Option<Bar>,
    /// The list.
    pub rows: Vec<ListRow>,
    /// The row the buttons act on.
    pub focus: usize,
    /// Said below the list.
    pub note: String,
    /// Whether some rows go and others stay.
    pub sides: Option<Sides>,
}

/// Where the buttons act in search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchFocus {
    /// The key in this row and column.
    Key(usize, usize),
    /// This one of the games found.
    Found(usize),
}

/// Search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchView {
    /// What was typed.
    pub query: String,
    /// What the buttons act on.
    pub focus: SearchFocus,
    /// The games found, with their consoles.
    pub found: Vec<Row>,
    /// Said when there are none.
    pub note: &'static str,
}

/// How it stands with a Wi-Fi network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkState {
    /// It is in use.
    Connected,
    /// It is about to be.
    Connecting,
    /// Joining it went wrong.
    Trouble,
    /// None of these.
    Other,
}

/// What is heard of a network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    /// How strong it is, from 1 to 4.
    pub bars: u8,
    /// Whether it has a password.
    pub is_locked: bool,
}

/// A Wi-Fi network in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkRow {
    /// Its name, and how it stands with it.
    pub row: Row,
    /// The same for the colours.
    pub state: NetworkState,
    /// None for the row that leads to a network that hides.
    pub signal: Option<Signal>,
}

/// What there is to see of the Wi-Fi networks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworksShown {
    /// The list.
    All,
    /// None yet.
    Looking,
    /// Wi-Fi is off.
    Off,
    /// Wi-Fi does not work.
    Missing,
}

/// The Wi-Fi networks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworksView {
    /// Whether there is a list.
    pub shown: NetworksShown,
    /// The list. Empty without one.
    pub rows: Vec<NetworkRow>,
    /// The row the buttons act on.
    pub focus: usize,
}

/// What is on the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// Small letters.
    Small,
    /// Capital letters.
    Capitals,
    /// Signs.
    Symbols,
}

impl Layer {
    /// The rows of keys above the wide ones.
    #[must_use]
    pub const fn keys(self) -> [&'static str; 4] {
        match self {
            Self::Small => ["1234567890", "qwertyuiop", "asdfghjkl-", "zxcvbnm._@"],
            Self::Capitals => ["1234567890", "QWERTYUIOP", "ASDFGHJKL-", "ZXCVBNM._@"],
            Self::Symbols => ["1234567890", "!@#$%^&*()", "`~+={}[]|\\", ":;\"'<>,.?/"],
        }
    }
}

/// A text that is being typed.
#[derive(Clone, PartialEq, Eq)]
pub struct TypingView {
    /// What was typed so far.
    pub text: String,
    /// Said about it.
    pub note: &'static str,
    /// Whether the note is bad news.
    pub is_wrong: bool,
    /// What is on the keys.
    pub layer: Layer,
    /// The row and column of the key the buttons act on. Below the letters are five wide keys.
    pub focus: (usize, usize),
    /// What the last key does.
    pub send: &'static str,
    /// Whether it does that now.
    pub can_send: bool,
}

/// The text may be a password.
impl fmt::Debug for TypingView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut view = formatter.debug_struct("TypingView");
        view.field("focus", &self.focus).finish_non_exhaustive()
    }
}

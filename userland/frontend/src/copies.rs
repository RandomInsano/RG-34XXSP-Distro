//! Whether a game is a known copy: its checksum is looked up in lists of the copies that people have found. The same lists
//! and rules as the distribution's `rg-good`.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use flate2::Crc;

use crate::limits::COPY_MAX_SIZE;

/// How much is read before looking whether to go on. Whole groups of four bytes.
const PIECE: usize = 1 << 20;

/// What is known about a copy of a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    /// Several people found the same.
    Verified,
    /// Someone found the same, and it is not known to be bad.
    Known,
    /// Someone found the same, and it is damaged.
    Bad,
    /// Nobody did.
    Unknown,
}

impl Finding {
    const ALL: [Self; 4] = [Self::Verified, Self::Known, Self::Bad, Self::Unknown];

    /// How it is said to the user.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Verified => "Verified copy",
            Self::Known => "Known copy",
            Self::Bad => "Known bad dump",
            Self::Unknown => "Not a known copy",
        }
    }

    /// Its name in the user's file: never change one.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Known => "known",
            Self::Bad => "bad",
            Self::Unknown => "unknown",
        }
    }

    /// The copy with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|copy| copy.name() == name)
    }

    /// What the tags in a listed name say.
    fn tagged(name: &str) -> Self {
        let tags = name.split('[').skip(1);
        let mut tags = tags.filter_map(|rest| Some(rest.split_once(']')?.0));
        let is_bad = |tag: &str| {
            let number = tag.strip_prefix(['b', 'x']);
            number.is_some_and(|number| number.bytes().all(|digit| digit.is_ascii_digit()))
        };
        if tags.clone().any(is_bad) {
            Self::Bad
        } else if tags.any(|tag| tag == "!") {
            Self::Verified
        } else {
            Self::Known
        }
    }
}

/// How the bytes of a Nintendo 64 game are arranged. The lists have the console's own order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    AsItIs,
    /// Every two bytes are swapped.
    Pairs,
    /// Every four bytes are backwards.
    Fours,
}

impl Order {
    fn of(console: &str, start: &[u8]) -> Self {
        match start.get(..4) {
            Some([0x37, 0x80, 0x40, 0x12]) if console == "n64" => Self::Pairs,
            Some([0x40, 0x12, 0x37, 0x80]) if console == "n64" => Self::Fours,
            _ => Self::AsItIs,
        }
    }

    fn put_right(self, piece: &mut [u8]) {
        match self {
            Self::AsItIs => {}
            Self::Pairs => {
                let (pairs, _) = piece.as_chunks_mut::<2>();
                pairs.iter_mut().for_each(|pair| pair.reverse());
            }
            Self::Fours => {
                let (fours, _) = piece.as_chunks_mut::<4>();
                fours.iter_mut().for_each(|four| four.reverse());
            }
        }
    }
}

/// How much was put before the game itself by those who copied it, which most lists leave out.
fn header(console: &str, start: &[u8], size: u64) -> usize {
    match console {
        "nes" if start.starts_with(b"NES\x1a") => 16,
        "lynx" if start.starts_with(b"LYNX") => 64,
        "snes" | "tg16" | "sms" if size % 1024 == 512 => 512,
        _ => 0,
    }
}

/// Looks up a game's file in the list of its console. It reads all of the file, so that the system has it in memory when the
/// game starts. None if `goes_on` said to stop: it is asked again and again, with how many percent have been read.
///
/// # Errors
///
/// When there is no list, or the file cannot be read or is far too large.
pub fn look_up(
    lists: &Path,
    console: &str,
    file: &Path,
    mut goes_on: impl FnMut(u8) -> bool,
) -> io::Result<Option<Finding>> {
    let list = File::open(lists.join(format!("{console}.txt")))?;
    let mut file = File::open(file)?;
    let size = file.metadata()?.len();
    if size > COPY_MAX_SIZE {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let (mut whole, mut without_header) = (Crc::new(), Crc::new());
    let mut piece = Vec::with_capacity(PIECE);
    let mut start = None;
    loop {
        if !goes_on(percent(whole.amount(), size)) {
            return Ok(None);
        }
        piece.clear();
        let limit = u64::try_from(PIECE).map_err(io::Error::other)?;
        if file.by_ref().take(limit).read_to_end(&mut piece)? == 0 {
            break;
        }
        let skipped = start.map_or_else(|| header(console, &piece, size), |_| 0);
        let (order, _) = *start.get_or_insert_with(|| (Order::of(console, &piece), skipped));
        order.put_right(&mut piece);
        whole.update(&piece);
        without_header.update(piece.get(skipped..).unwrap_or_default());
    }
    let sums = [whole, without_header].map(|sum| format!("{:08X} {} ", sum.sum(), sum.amount()));
    find(BufReader::new(list), &sums).map(Some)
}

/// Whole percents, so that a file is not all read until it is.
fn percent(done: u32, size: u64) -> u8 {
    let percent = u64::from(done).saturating_mul(100).checked_div(size);
    percent.map_or(0, |percent| u8::try_from(percent).unwrap_or(100))
}

/// Finds the first of the sums that is in a list. Its lines are the sum, the size and the name.
fn find(list: impl BufRead, sums: &[String; 2]) -> io::Result<Finding> {
    let [whole, without_header] = sums;
    let mut second = None;
    for line in list.lines() {
        let line = line?;
        if let Some(name) = line.strip_prefix(whole) {
            return Ok(Finding::tagged(name));
        }
        second = second.or_else(|| line.strip_prefix(without_header).map(Finding::tagged));
    }
    Ok(second.unwrap_or(Finding::Unknown))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::test_folder::test_folder;

    fn sum(data: &[u8], name: &str) -> String {
        let mut sum = Crc::new();
        sum.update(data);
        format!("{:08X} {} {name}\n", sum.sum(), sum.amount())
    }

    fn game() -> Vec<u8> {
        let numbers = 0..4096_u32;
        numbers.map(|number| (number * 7 % 251) as u8).collect()
    }

    #[test]
    fn a_copy_is_known_by_its_contents_whatever_was_put_before_or_swapped() {
        let folder = test_folder("copies");
        let file = folder.join("game");
        let game = game();
        let look = |console: &str, data: &[u8]| {
            fs::write(&file, data).unwrap();
            look_up(&folder, console, &file, |_| true).unwrap()
        };
        for console in ["nes", "lynx", "snes", "gb"] {
            let list = sum(b"other", "Other") + &sum(&game, "Game (U) [!].rom");
            fs::write(folder.join(format!("{console}.txt")), list).unwrap();
            assert_eq!(look(console, &game), Some(Finding::Verified));
            assert_eq!(look(console, &game[1..]), Some(Finding::Unknown));
        }
        let with = |start: &[u8], length| {
            let mut header = start.to_vec();
            header.resize(length, 0);
            [&header, &*game].concat()
        };
        assert_eq!(look("nes", &with(b"NES\x1a", 16)), Some(Finding::Verified));
        assert_eq!(look("lynx", &with(b"LYNX", 64)), Some(Finding::Verified));
        assert_eq!(look("snes", &with(b"", 512)), Some(Finding::Verified));
        assert_eq!(look("gb", &with(b"", 512)), Some(Finding::Unknown));
    }

    #[test]
    fn a_nintendo_64_game_is_known_in_any_order_of_its_bytes() {
        let folder = test_folder("copies-order");
        let file = folder.join("game");
        let mut game = game();
        game[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
        fs::write(folder.join("n64.txt"), sum(&game, "Game (U)")).unwrap();
        for order in [Order::AsItIs, Order::Pairs, Order::Fours] {
            let mut swapped = game.clone();
            order.put_right(&mut swapped);
            fs::write(&file, swapped).unwrap();
            let found = look_up(&folder, "n64", &file, |_| true).unwrap();
            assert_eq!(found, Some(Finding::Known), "{order:?}");
        }
    }

    #[test]
    fn it_stops_when_told_and_says_when_it_cannot_know() {
        let folder = test_folder("copies-stop");
        let file = folder.join("game");
        fs::write(&file, vec![0; 3 * PIECE]).unwrap();
        assert!(look_up(&folder, "gb", &file, |_| true).is_err());
        fs::write(folder.join("gb.txt"), "").unwrap();
        let mut pieces = 0;
        let stopped = look_up(&folder, "gb", &file, |_| {
            pieces += 1;
            pieces < 3
        });
        assert_eq!((stopped.unwrap(), pieces), (None, 3));
    }

    #[test]
    fn the_tags_say_what_kind_of_copy_it_is() {
        let kinds = [
            ("A (U) [!]", Finding::Verified),
            ("A (U)", Finding::Known),
            ("A (U) [h1][o2]", Finding::Known),
            ("A (U) [Bonus]", Finding::Known),
            ("A (U) [b]", Finding::Bad),
            ("A (U) [b12][o1]", Finding::Bad),
            ("A (U) [x]", Finding::Bad),
        ];
        for (name, kind) in kinds {
            assert_eq!(Finding::tagged(name), kind, "{name}");
        }
    }
}

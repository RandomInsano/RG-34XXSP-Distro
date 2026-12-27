//! What `rg-about` says about the handheld: a name and a value in each line. What it does not know, it leaves out.

use crate::limits::FACT_MAX_LENGTH;
use crate::text;

/// What is known of the handheld. A text is empty, and a number 0, if it is not known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// What it is sold as.
    pub model: String,
    /// Its processor.
    pub processor: String,
    /// Its memory without what the kernel keeps for itself, in units of 1024 bytes.
    memory: u64,
    /// `LPDDR4`.
    memory_kind: String,
    /// Which of the screens that this handheld is made with.
    screen: String,
    /// The size of the SD card, in bytes.
    card: u64,
    /// The room on the part of the card with the games, in bytes. None: it is not there.
    free: Option<u64>,
    /// The number of its processor.
    chip: String,
    /// The distribution.
    pub system: String,
    /// The kernel's version.
    pub linux: String,
}

/// Reads what `rg-about` says.
#[must_use]
pub fn read_facts(text: &str) -> Facts {
    let mut facts = Facts::default();
    for line in text.lines() {
        let (name, value) = line.split_once(' ').unwrap_or((line, ""));
        let words = || {
            let plain = value.trim().chars().filter(|letter| !letter.is_control());
            plain.take(FACT_MAX_LENGTH).collect::<String>()
        };
        let number = value.trim().parse().ok();
        match name {
            "model" => facts.model = words(),
            "processor" => facts.processor = words(),
            "memory" => facts.memory = number.unwrap_or_default(),
            "memory-kind" => facts.memory_kind = words(),
            "screen" => facts.screen = words(),
            "card" => facts.card = number.unwrap_or_default(),
            "free" => facts.free = number,
            "chip" => facts.chip = words(),
            "system" => facts.system = words(),
            "linux" => facts.linux = words(),
            _ => {}
        }
    }
    facts
}

impl Facts {
    /// `2 GB, LPDDR4`. The kernel keeps some for itself, so it is less than there is.
    #[must_use]
    pub fn memory_text(&self) -> String {
        let size = match self.memory.div_ceil(1024 * 1024) {
            0 => String::new(),
            gigabytes => format!("{gigabytes} GB"),
        };
        joined(&[&size, &self.memory_kind])
    }

    /// `Version 2`.
    #[must_use]
    pub fn screen_text(&self) -> String {
        match &*self.screen {
            "" => String::new(),
            version => format!("Version {version}"),
        }
    }

    /// `128 GB, 41 GB free`.
    #[must_use]
    pub fn card_text(&self) -> String {
        if self.card == 0 {
            return String::new();
        }
        let free = self.free.map(|free| format!("{} free", text::size(free)));
        joined(&[&text::size(self.card), &free.unwrap_or_default()])
    }

    /// `5C23 4F18 B260 7E93`.
    #[must_use]
    pub fn chip_text(&self) -> String {
        let letters: Vec<_> = self.chip.to_uppercase().chars().collect();
        let groups = letters
            .chunks(4)
            .map(|group| group.iter().collect::<String>());
        groups.collect::<Vec<_>>().join(" ")
    }
}

/// Those that are not empty.
fn joined(texts: &[&str]) -> String {
    let known = texts.iter().filter(|text| !text.is_empty());
    known.copied().collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_known_is_told_in_short() {
        let facts = read_facts(
            "memory 2036000\nmemory-kind LPDDR4\nscreen 1 (NV3052C)\ncard 127865454592\n\
             free 40960000000\nchip 5c234f18b2607e93\nnonsense\n",
        );
        assert_eq!(facts.memory_text(), "2 GB, LPDDR4");
        assert_eq!(facts.screen_text(), "Version 1 (NV3052C)");
        assert_eq!(facts.card_text(), "128 GB, 41 GB free");
        assert_eq!(facts.chip_text(), "5C23 4F18 B260 7E93");
    }

    #[test]
    fn what_is_not_known_is_left_out() {
        let nothing = read_facts("memory x\nfree\n");
        assert_eq!(nothing, Facts::default());
        let texts = [
            nothing.memory_text(),
            nothing.screen_text(),
            nothing.card_text(),
            nothing.chip_text(),
        ];
        assert!(texts.iter().all(String::is_empty));
        assert_eq!(read_facts("memory 986000").memory_text(), "1 GB");
        assert_eq!(read_facts("card 64000000000").card_text(), "64 GB");
    }
}

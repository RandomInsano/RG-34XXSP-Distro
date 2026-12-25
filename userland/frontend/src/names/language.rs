//! The languages a game can speak.

/// A language that game names mention.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "each is the language it names")]
pub enum Language {
    English,
    Spanish,
    French,
    German,
    Italian,
    Portuguese,
    BrazilianPortuguese,
    Japanese,
    Polish,
    Russian,
    Dutch,
    Swedish,
    Finnish,
    Norwegian,
    Danish,
    Greek,
    Korean,
    Chinese,
    Serbian,
}

/// How a language is written in full, in `GoodTools` names and in No-Intro names, which lack some.
type Spelling = (Language, &'static str, &'static str, &'static str);

/// In the order of the numbers that `frontend.txt` holds. Only add at the end.
const SPELLINGS: [Spelling; 19] = [
    (Language::English, "English", "Eng", "En"),
    (Language::Spanish, "Spanish", "Spa", "Es"),
    (Language::French, "French", "Fre", "Fr"),
    (Language::German, "German", "Ger", "De"),
    (Language::Italian, "Italian", "Ita", "It"),
    (Language::Portuguese, "Portuguese", "Por", "Pt"),
    (
        Language::BrazilianPortuguese,
        "Brazilian Portuguese",
        "Bra",
        "",
    ),
    (Language::Japanese, "Japanese", "Jap", "Ja"),
    (Language::Polish, "Polish", "Pol", "Pl"),
    (Language::Russian, "Russian", "Rus", "Ru"),
    (Language::Dutch, "Dutch", "Dut", "Nl"),
    (Language::Swedish, "Swedish", "Swe", "Sv"),
    (Language::Finnish, "Finnish", "Fin", "Fi"),
    (Language::Norwegian, "Norwegian", "Nor", "No"),
    (Language::Danish, "Danish", "Dan", "Da"),
    (Language::Greek, "Greek", "Gre", "El"),
    (Language::Korean, "Korean", "Kor", "Ko"),
    (Language::Chinese, "Chinese", "Chi", "Zh"),
    (Language::Serbian, "Serbian", "Ser", "Sr"),
];

impl Language {
    /// Every language, in the order lists show them.
    pub fn all() -> impl Iterator<Item = Self> {
        SPELLINGS.iter().map(|spelling| spelling.0)
    }

    /// The number that saved settings use.
    #[must_use]
    pub fn number(self) -> usize {
        Self::all()
            .position(|language| language == self)
            .unwrap_or_default()
    }

    /// The language with this number in saved settings.
    #[must_use]
    pub fn from_number(number: usize) -> Option<Self> {
        Self::all().nth(number)
    }

    /// The name to show.
    #[must_use]
    pub fn name(self) -> &'static str {
        SPELLINGS
            .iter()
            .find(|spelling| spelling.0 == self)
            .map_or("", |spelling| spelling.1)
    }

    /// The language with this `GoodTools` code, such as `Eng`.
    pub(super) fn from_three_letters(code: &str) -> Option<Self> {
        SPELLINGS
            .iter()
            .find(|spelling| spelling.2 == code)
            .map(|spelling| spelling.0)
    }

    /// The language with this No-Intro code, such as `En`.
    pub(super) fn from_two_letters(code: &str) -> Option<Self> {
        SPELLINGS
            .iter()
            .find(|spelling| !code.is_empty() && spelling.3 == code)
            .map(|spelling| spelling.0)
    }

    fn bit(self) -> u32 {
        u32::try_from(self.number()).map_or(0, |number| 1_u32.wrapping_shl(number))
    }
}

/// Any number of languages, without an order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Languages(u32);

impl Languages {
    /// Adds a language.
    pub fn insert(&mut self, language: Language) {
        self.0 |= language.bit();
    }

    /// Adds every language of the other set.
    pub fn insert_all(&mut self, others: Self) {
        self.0 |= others.0;
    }

    /// Whether the language is in the set.
    #[must_use]
    pub fn contains(self, language: Language) -> bool {
        self.0 & language.bit() != 0
    }

    /// Whether the sets have a language in common.
    #[must_use]
    pub const fn overlaps(self, others: Self) -> bool {
        self.0 & others.0 != 0
    }

    /// Whether there is no language in the set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// How many languages there are.
    #[must_use]
    pub const fn count(self) -> u32 {
        self.0.count_ones()
    }

    /// One bit for each language, by its number.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl FromIterator<Language> for Languages {
    fn from_iter<I: IntoIterator<Item = Language>>(languages: I) -> Self {
        let mut set = Self::default();
        for language in languages {
            set.insert(language);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_numbers_never_change() {
        assert_eq!(Language::English.number(), 0);
        assert_eq!(Language::Japanese.number(), 7);
        assert_eq!(Language::Serbian.number(), 18);
        for language in Language::all() {
            assert_eq!(Language::from_number(language.number()), Some(language));
        }
        assert_eq!(Language::from_number(19), None);
    }

    #[test]
    fn a_set_holds_what_was_put_in() {
        let set: Languages = [Language::English, Language::Greek].into_iter().collect();
        assert_eq!(set.count(), 2);
        assert!(set.contains(Language::Greek));
        assert!(!set.contains(Language::Korean));
        assert!(!set.overlaps(Languages::default()));
    }
}

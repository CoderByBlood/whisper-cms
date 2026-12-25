//! What is particular to a language: the forms of its words, its own letters, and its very common words
//! (specs/030-site-search research R2, R4, R5). Nothing of `frostem` leaves this module.

use frostem::{Algorithm, Stemmer};

/// A language with rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rules {
    Arabic,
    Danish,
    Dutch,
    English,
    Finnish,
    French,
    German,
    Greek,
    Hungarian,
    Italian,
    Norwegian,
    Portuguese,
    Romanian,
    Russian,
    Spanish,
    Swedish,
    Tamil,
    Turkish,
}

impl Rules {
    /// The rules of the language `code`, without its region.
    pub fn of(code: &str) -> Option<Self> {
        Some(match code {
            "ar" => Self::Arabic,
            "da" => Self::Danish,
            "de" => Self::German,
            "el" => Self::Greek,
            "en" => Self::English,
            "es" => Self::Spanish,
            "fi" => Self::Finnish,
            "fr" => Self::French,
            "hu" => Self::Hungarian,
            "it" => Self::Italian,
            "nb" | "nn" | "no" => Self::Norwegian,
            "nl" => Self::Dutch,
            "pt" => Self::Portuguese,
            "ro" => Self::Romanian,
            "ru" => Self::Russian,
            "sv" => Self::Swedish,
            "ta" => Self::Tamil,
            "tr" => Self::Turkish,
            _ => return None,
        })
    }

    /// The published algorithm, the letters that look like others with accents and are not, and the
    /// very common words: sorted, one a line, each as a search has it.
    const fn parts(self) -> (Algorithm, &'static str, &'static str) {
        match self {
            Self::Arabic => (Algorithm::Arabic, "", include_str!("common/arabic.txt")),
            Self::Danish => (Algorithm::Danish, "æøå", include_str!("common/danish.txt")),
            Self::Dutch => (Algorithm::Dutch, "", include_str!("common/dutch.txt")),
            Self::English => (Algorithm::English, "", include_str!("common/english.txt")),
            Self::Finnish => (
                Algorithm::Finnish,
                "åäö",
                include_str!("common/finnish.txt"),
            ),
            Self::French => (Algorithm::French, "", include_str!("common/french.txt")),
            Self::German => (Algorithm::German, "äöüß", include_str!("common/german.txt")),
            Self::Greek => (Algorithm::Greek, "", include_str!("common/greek.txt")),
            Self::Hungarian => (
                Algorithm::Hungarian,
                "áéíóöőúüű",
                include_str!("common/hungarian.txt"),
            ),
            Self::Italian => (Algorithm::Italian, "", include_str!("common/italian.txt")),
            Self::Norwegian => (
                Algorithm::Norwegian,
                "æøå",
                include_str!("common/norwegian.txt"),
            ),
            Self::Portuguese => (
                Algorithm::Portuguese,
                "",
                include_str!("common/portuguese.txt"),
            ),
            Self::Romanian => (
                Algorithm::Romanian,
                "ăâîșț",
                include_str!("common/romanian.txt"),
            ),
            Self::Russian => (Algorithm::Russian, "й", include_str!("common/russian.txt")),
            Self::Spanish => (Algorithm::Spanish, "ñ", include_str!("common/spanish.txt")),
            Self::Swedish => (
                Algorithm::Swedish,
                "åäö",
                include_str!("common/swedish.txt"),
            ),
            Self::Tamil => (Algorithm::Tamil, "", include_str!("common/tamil.txt")),
            Self::Turkish => (
                Algorithm::Turkish,
                "çğıöşü",
                include_str!("common/turkish.txt"),
            ),
        }
    }

    /// What the forms of `written` share, a word in lower case with its accents.
    pub fn stem(self, written: &str) -> String {
        Stemmer::new(self.parts().0).stem(written).into_owned()
    }

    /// Its own letters.
    pub const fn letters(self) -> &'static str {
        self.parts().1
    }

    /// Whether `word` is so common that a search does without it.
    pub fn is_common(self, word: &str) -> bool {
        self.parts().2.lines().any(|common| common == word)
    }
}

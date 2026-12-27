//! Which value applies, and the settings of an extension as it gets them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};

use super::{SettingDeclaration, SettingDeclarations, SettingName, SettingPart, SettingValue};
use crate::configuration::BaseAddress;
use crate::media::{Library, MediaReference};
use crate::template::Value;
use crate::theme::to_json;

/// The checked values of one settings file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileValues(BTreeMap<SettingName, SettingValue>);

impl FileValues {
    /// Adds a value.
    pub(super) fn keep(&mut self, name: SettingName, value: SettingValue) {
        self.0.insert(name, value);
    }

    /// The values of this file, and those of `below` for settings that it does not have. A value takes the
    /// place of another as a whole.
    #[must_use]
    pub fn over(&self, below: &Self) -> Self {
        let all = below.0.iter().chain(&self.0);
        Self(
            all.map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        )
    }

    /// The media in it, each with its setting and the part of the value that it is.
    pub fn media(&self) -> impl Iterator<Item = (&SettingName, SettingPart<'_>, &MediaReference)> {
        self.0.iter().flat_map(|(name, value)| {
            let media = value.media().into_iter();
            media.map(move |(part, reference)| (name, part, reference))
        })
    }

    /// Whether it gives `name` a value.
    #[must_use]
    pub fn has(&self, name: &SettingName) -> bool {
        self.0.contains_key(name)
    }
}

/// Where the value of a setting comes from in an environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// The environment's own file.
    Own,
    /// The file for every environment.
    Shared,
    /// The child theme that shows the site, whose parent declares it.
    Child,
    /// The declaration.
    Default,
    /// Nowhere: it has no value.
    None,
}

impl Source {
    /// The name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Shared => "shared",
            Self::Child => "child",
            Self::Default => "default",
            Self::None => "none",
        }
    }

    /// That of the setting `declared`, where the environment's file has `own`, the shared one `shared`, and a
    /// child theme the defaults `child`.
    #[must_use]
    pub fn of(
        declared: &SettingDeclaration,
        own: &FileValues,
        shared: &FileValues,
        child: &FileValues,
    ) -> Self {
        let name = declared.name();
        if own.has(name) {
            Self::Own
        } else if shared.has(name) {
            Self::Shared
        } else if child.has(name) {
            Self::Child
        } else if declared.default().is_some() {
            Self::Default
        } else {
            Self::None
        }
    }
}

/// Why values do not make the settings of an extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unresolved {
    /// These settings need a value and have none, in the order of the manifest.
    Missing(Vec<SettingName>),
    /// The values take this many bytes, more than [`Settings::MAX`].
    TooLarge(usize),
}

/// What reading a setting gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading<'a> {
    /// Its value as JSON.
    Value(&'a str),
    /// It has no value.
    NoValue,
    /// The extension declares no such setting.
    Unknown,
}

/// The hash of a setting's name, made of eight bytes at a time. An extension could choose names that have the same, which costs only
/// itself, and little: it has a hundred at most.
#[derive(Clone)]
struct OfName(u64);

impl Default for OfName {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for OfName {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks();
        let words = words.iter().map(|word| u64::from_le_bytes(*word));
        for part in words.chain(rest.iter().map(|byte| u64::from(*byte))) {
            let mixed = (self.0 ^ part).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            // The last bits of a product say nothing of the first bits of what was multiplied.
            self.0 = mixed ^ (mixed >> 32);
        }
    }

    /// The table takes a name's place from the last bits, and tells names apart by the first.
    fn finish(&self) -> u64 {
        self.0
    }
}

/// The settings of one extension in one environment: checked, and fixed until the server ends.
#[derive(Clone)]
pub struct Settings {
    /// Each setting that is declared, with its value as JSON. Extensions look here again and again.
    texts: HashMap<Box<[u8]>, Option<String>, BuildHasherDefault<OfName>>,
    values: Value,
}

impl Settings {
    /// The most bytes that the values of an extension take together with their names, as JSON.
    pub const MAX: usize = 64 << 10;

    /// The settings that `declared` and the `values` of the files give, on a site at `base` whose
    /// sources of media are `library`.
    ///
    /// # Errors
    ///
    /// [`Unresolved`].
    pub fn new(
        declared: &SettingDeclarations,
        values: &FileValues,
        base: &BaseAddress,
        library: &Library,
    ) -> Result<Self, Unresolved> {
        let of = |one: &SettingDeclaration| values.0.get(one.name()).or(one.default()).cloned();
        let all: Vec<_> = declared.all().iter().map(|one| (one, of(one))).collect();
        let missing: Vec<_> = all
            .iter()
            .filter(|(one, value)| one.about().required && value.is_none())
            .map(|(one, _)| one.name().clone())
            .collect();
        if !missing.is_empty() {
            return Err(Unresolved::Missing(missing));
        }
        let given = all.iter().map(|(one, value)| {
            let value = value.as_ref().map(|value| value.given(base, library));
            (one.name().as_str(), value)
        });
        let given: Vec<_> = given.collect();
        let texts = given.iter().map(|(name, value)| {
            let text = value.as_ref().map(|value| to_json(value, name));
            (name.as_bytes().into(), text)
        });
        let texts = texts.collect();
        let values = given
            .into_iter()
            .filter_map(|(name, value)| value.map(|value| (name, value)));
        let settings = Self {
            texts,
            values: Value::fields(values),
        };
        let size = settings.json().len();
        if size > Self::MAX {
            Err(Unresolved::TooLarge(size))
        } else {
            Ok(settings)
        }
    }

    /// Whether the defaults of `declared` alone take more than may be.
    pub(super) fn defaults_are_too_large(declared: &[SettingDeclaration]) -> bool {
        let defaults = declared.iter().filter_map(|one| {
            one.default()
                .map(|value| (one.name().as_str(), value.given_at(None)))
        });
        to_json(&Value::fields(defaults), "").len() > Self::MAX
    }

    /// The setting `name`, which may be anything that an extension says.
    #[must_use]
    pub fn read(&self, name: impl AsRef<[u8]>) -> Reading<'_> {
        self.texts
            .get(name.as_ref())
            .map_or(Reading::Unknown, |text| {
                text.as_deref().map_or(Reading::NoValue, Reading::Value)
            })
    }

    /// Every setting that has a value, for templates.
    #[must_use]
    pub const fn values(&self) -> &Value {
        &self.values
    }

    /// Every setting that has a value, as one object of JSON: the same text for the same values.
    #[must_use]
    pub fn json(&self) -> String {
        to_json(&self.values, "")
    }

    /// How many settings are declared.
    #[must_use]
    pub fn count(&self) -> usize {
        self.texts.len()
    }
}

impl PartialEq for Settings {
    fn eq(&self, other: &Self) -> bool {
        self.texts == other.texts
    }
}

impl Eq for Settings {}

impl fmt::Debug for Settings {
    /// Only the names, as values must not get into a log (FR-021).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.texts.keys().map(|name| String::from_utf8_lossy(name));
        let names: BTreeSet<_> = names.collect();
        f.debug_tuple("Settings").field(&names).finish()
    }
}

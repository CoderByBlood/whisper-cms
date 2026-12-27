//! The addresses that a provider of media declares, with places for what differs between media
//! (specs/037-media-references research R6).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::address::encode;
use crate::configuration::InvalidValue;
use crate::serving_way::HostName;
use crate::setting::SettingName;

/// What an address of a provider is for, which decides what it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AddressOf {
    /// A medium with the service.
    Medium,
    /// A variant of a picture with the service.
    Variant,
    /// A variant of a picture of the site.
    Local,
}

impl AddressOf {
    /// The names of the places that such an address has, each once.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        self.places().iter().copied().map(Place::as_str)
    }

    /// The places that such an address has, each once.
    const fn places(self) -> &'static [Place] {
        match self {
            Self::Medium => &[Place::Name],
            Self::Variant => &[Place::Name, Place::Width],
            Self::Local => &[Place::Address, Place::Width],
        }
    }
}

/// What differs between the addresses of one site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The name of the medium, encoded part by part.
    Name,
    /// The width of the variant.
    Width,
    /// The whole address of a picture of the site, encoded as one part.
    Address,
}

impl Place {
    /// The name that it has between `{` and `}`.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Width => "width",
            Self::Address => "address",
        }
    }
}

/// A part of an address.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    /// This text.
    Text(String),
    /// What the site gives for this value.
    Value(SettingName),
    /// What this place is for.
    Place(Place),
}

/// What is wrong with an address.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AddressFault {
    /// It is longer than an address can be.
    #[error("must be at most {} characters long", AddressForm::MAX)]
    TooLong,
    /// Something else than `https://` is at the beginning.
    #[error("must begin with `https://`")]
    Scheme,
    /// The host is no name in lower case, or has no path after it.
    #[error("must have the name of a host in lower case after `https://`, and then `/`")]
    Host,
    /// A user name.
    #[error("must not have a user name")]
    User,
    /// A port.
    #[error("must not have a port")]
    Port,
    /// A part after `#`.
    #[error("must not have a part after `#`")]
    Fragment,
    /// A character that addresses do not have as it is.
    #[error("has a character that must be written with `%`")]
    Character,
    /// A brace without its other half.
    #[error("has a `{{` or `}}` without the other")]
    Brace,
    /// A part of the path that browsers leave out.
    #[error("must not have the part `.` or `..` in its path")]
    Dots,
    /// A place that nothing is known for.
    #[error("`{{{0}}}` is not declared")]
    Unknown(String),
    /// A place in the host for something other than a value.
    #[error("`{{{0}}}` must not be in the host")]
    InHost(&'static str),
    /// A place that is there twice.
    #[error("must have `{{{0}}}` only once")]
    Twice(&'static str),
    /// A place that has to be there.
    #[error("must have `{{{0}}}`")]
    Lacks(&'static str),
}

/// A mistake in an address, at its place in the text.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{fault}")]
pub struct AddressProblem {
    /// The character, from 1.
    pub column: usize,
    /// What is wrong.
    pub fault: AddressFault,
}

/// An address of a provider: `https`, with a host in which only values of the site can differ. No medium can so
/// lead to another host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressForm {
    written: String,
    host: Vec<Part>,
    /// From the first `/`.
    path: Vec<Part>,
}

impl AddressForm {
    /// The most characters that one has.
    pub const MAX: usize = 2048;

    /// Reads an address for `of`, in which the `values` may stand too.
    ///
    /// ```
    /// use domain::media::{AddressFault, AddressForm, AddressOf};
    ///
    /// let read = |text| AddressForm::parse(text, AddressOf::Medium, &[]);
    /// assert!(read("https://media.example/{name}").is_ok());
    /// let problem = read("https://media.example/{nam}").unwrap_err();
    /// assert_eq!((problem.column, problem.fault), (23, AddressFault::Unknown("nam".to_owned())));
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`AddressProblem`].
    pub fn parse(
        text: &str,
        of: AddressOf,
        values: &[SettingName],
    ) -> Result<Self, AddressProblem> {
        let at = |at: usize, fault| AddressProblem {
            column: { text.char_indices() }.filter(|(one, _)| *one < at).count() + 1,
            fault,
        };
        if text.chars().count() > Self::MAX {
            return Err(at(text.len(), AddressFault::TooLong));
        }
        let rest = (text.strip_prefix(HTTPS)).ok_or_else(|| at(0, AddressFault::Scheme))?;
        let slash = rest.find('/').map(|slash| HTTPS.len() + slash);
        let path = slash.ok_or_else(|| at(text.len(), AddressFault::Host))?;
        let mut reader = Reader {
            text,
            of,
            values,
            found: Vec::new(),
        };
        let host = reader
            .parts(HTTPS.len()..path, true)
            .map_err(|(place, fault)| at(place, fault))?;
        if !is_host(&host) {
            return Err(at(HTTPS.len(), AddressFault::Host));
        }
        let path = reader
            .parts(path..text.len(), false)
            .map_err(|(place, fault)| at(place, fault))?;
        let mut needed = of.places().iter();
        if let Some(place) = needed.find(|place| !reader.found.contains(place)) {
            return Err(at(text.len(), AddressFault::Lacks(place.as_str())));
        }
        if has_dots(&path) {
            return Err(at(HTTPS.len(), AddressFault::Dots));
        }
        Ok(Self {
            written: text.to_owned(),
            host,
            path,
        })
    }

    /// The address as it was written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.written
    }

    /// Its host as it was written, such as `{account}.photos.example`.
    #[must_use]
    pub fn host(&self) -> &str {
        let rest = self.written.strip_prefix(HTTPS).unwrap_or_default();
        rest.split('/').next().unwrap_or_default()
    }

    /// The address with `values` in it, and its host.
    pub(super) fn with(
        &self,
        values: &BTreeMap<SettingName, SourceValue>,
    ) -> Result<(HostName, FilledForm), Unfit> {
        let filled = |parts: &[Part]| {
            let filled = parts.iter().map(|part| match part {
                Part::Value(name) => {
                    let value = values.get(name).ok_or_else(|| Unfit::Lacks(name.clone()));
                    value.map(|value| Part::Text(value.as_str().to_owned()))
                }
                other => Ok(other.clone()),
            });
            filled.collect::<Result<Vec<_>, _>>()
        };
        let host = texts(&filled(&self.host)?);
        let host = HostName::parse(&host).map_err(|_| Unfit::Host(host))?;
        let path = filled(&self.path)?;
        if has_dots(&path) {
            return Err(Unfit::Dots);
        }
        let mut form = FilledForm {
            parts: Vec::new(),
            text: format!("{HTTPS}{}", host.as_str()),
        };
        for part in path {
            if let Part::Place(place) = part {
                form.parts.push((std::mem::take(&mut form.text), place));
            } else {
                form.text.push_str(&texts(&[part]));
            }
        }
        Ok((host, form))
    }
}

/// How every address begins.
const HTTPS: &str = "https://";

/// Why the values of a site do not fit an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Unfit {
    /// This one is not given.
    Lacks(SettingName),
    /// This is no host.
    Host(String),
    /// They make `.` or `..` a part of the path.
    Dots,
}

/// What a site gives a source for a value: 1–128 ASCII letters, digits, `.`, `_`, and `-`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceValue(String);

impl SourceValue {
    /// The most characters that one has.
    pub const MAX: usize = 128;

    /// Checks a value.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for one that breaks a rule.
    pub fn new(value: &str) -> Result<Self, InvalidValue> {
        let fits = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-');
        if (1..=Self::MAX).contains(&value.len()) && value.bytes().all(fits) {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must be 1 to 128 letters `a` to `z` in any case, digits, `.`, `_`, and `-`",
            })
        }
    }

    /// The value.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An address in which all that a site decides is filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FilledForm {
    /// The places, each with the text before it.
    parts: Vec<(String, Place)>,
    /// The text after them.
    text: String,
}

impl FilledForm {
    /// The address of `medium`, the name of one with the service or the address of a picture of the site, as
    /// the form is for one or the other, with `width` if it has one.
    pub(super) fn address(&self, medium: &str, width: u16) -> String {
        let mut address = String::new();
        for (text, place) in &self.parts {
            address.push_str(text);
            match place {
                Place::Address => encode(medium, &mut address),
                Place::Width => {
                    let _ = write!(address, "{width}");
                }
                Place::Name => {
                    for (index, part) in medium.split('/').enumerate() {
                        if index > 0 {
                            address.push('/');
                        }
                        encode(part, &mut address);
                    }
                }
            }
        }
        address.push_str(&self.text);
        address
    }
}

/// Reads the parts of an address.
struct Reader<'a> {
    text: &'a str,
    of: AddressOf,
    values: &'a [SettingName],
    /// The places so far, except those of values.
    found: Vec<Place>,
}

impl Reader<'_> {
    /// The parts in `range`, which is the host or what follows it; or a fault with the byte where it is.
    fn parts(
        &mut self,
        range: std::ops::Range<usize>,
        host: bool,
    ) -> Result<Vec<Part>, (usize, AddressFault)> {
        let mut parts = Vec::new();
        let mut at = range.start;
        let mut rest = self.text.get(range).unwrap_or_default();
        while !rest.is_empty() {
            let length = rest.find(['{', '}']).unwrap_or(rest.len());
            let (text, after) = rest.split_at(length);
            if let Some((bad, fault)) = fault_in(text, host) {
                return Err((at + bad, fault));
            }
            if !text.is_empty() {
                parts.push(Part::Text(text.to_owned()));
            }
            at += length;
            rest = after;
            if !rest.is_empty() {
                let place = rest.strip_prefix('{').and_then(|rest| rest.split_once('}'));
                let (place, after) = place.ok_or((at, AddressFault::Brace))?;
                parts.push(self.place(place, host).map_err(|fault| (at, fault))?);
                at += place.len() + 2;
                rest = after;
            }
        }
        Ok(parts)
    }

    /// The part for the place `name`.
    fn place(&mut self, name: &str, host: bool) -> Result<Part, AddressFault> {
        let known = { self.of.places().iter() }.find(|place| place.as_str() == name);
        let Some(&known) = known else {
            let value = self.values.iter().find(|value| value.as_str() == name);
            let value = value.ok_or_else(|| AddressFault::Unknown(name.to_owned()))?;
            return Ok(Part::Value(value.clone()));
        };
        if host {
            return Err(AddressFault::InHost(known.as_str()));
        }
        if self.found.contains(&known) {
            return Err(AddressFault::Twice(known.as_str()));
        }
        self.found.push(known);
        Ok(Part::Place(known))
    }
}

/// The first character of `text`, in the host or after it, that may not be there.
fn fault_in(text: &str, host: bool) -> Option<(usize, AddressFault)> {
    let bytes = text.as_bytes();
    let hex = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_hexdigit);
    text.char_indices().find_map(|(at, character)| {
        let fault = match character {
            '#' => AddressFault::Fragment,
            '@' if host => AddressFault::User,
            ':' if host => AddressFault::Port,
            'a'..='z' | '0'..='9' | '-' | '.' => return None,
            _ if host => AddressFault::Host,
            'A'..='Z' => return None,
            '%' if hex(at + 1) && hex(at + 2) => return None,
            _ if "/_~!$&()*+,;=:@?".contains(character) => return None,
            _ => AddressFault::Character,
        };
        Some((at, fault))
    })
}

/// Whether `parts` can be a host: with a letter for each value they are one.
fn is_host(parts: &[Part]) -> bool {
    HostName::parse(&texts(parts)).is_ok()
}

/// Whether the path that begins with `parts` has a part that browsers leave out.
fn has_dots(parts: &[Part]) -> bool {
    let path = texts(parts).to_ascii_lowercase().replace("%2e", ".");
    let path = path.split('?').next().unwrap_or_default();
    path.split('/').any(|part| matches!(part, "." | ".."))
}

/// The texts of `parts`, with a letter for each other part.
fn texts(parts: &[Part]) -> String {
    let texts = parts.iter().map(|part| match part {
        Part::Text(text) => text.as_str(),
        _ => "x",
    });
    texts.collect()
}

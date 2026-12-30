//! How far an address in an attribute is, so that no value gives it a scheme that is not permitted
//! (specs/089-page-feed-repairs research R6).

use super::Fault;
use crate::escape::SCHEMES;

/// The most letters that are kept of what can become a scheme: more than any permitted one has.
const LETTERS: usize = 8;

/// An address, or one of the addresses of a `srcset`, and what of a character reference has been read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Address {
    pub(super) at: At,
    /// What follows a `&`, until the reference ends.
    pub(super) reference: Option<String>,
}

/// How far it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum At {
    /// These letters of the template, in lowercase, and nothing else.
    Start(String),
    /// What is there could still become a scheme.
    Open,
    /// It has a permitted scheme, or can have none any more.
    Settled,
    /// It has, or could have, a scheme that is not permitted.
    Forbidden,
    /// After the address, in what a `srcset` says of it.
    Descriptor,
}

/// The character of the reference `&#…;` with `number`.
fn numbered(number: &str) -> char {
    let code = number
        .strip_prefix(['x', 'X'])
        .map_or_else(|| number.parse(), |hex| u32::from_str_radix(hex, 16));
    code.ok().and_then(char::from_u32).unwrap_or('\u{fffd}')
}

/// Whether `character` is a part of the reference of which `read` was read before, after its `&`.
fn refers(read: &str, character: char) -> bool {
    match read.strip_prefix('#') {
        None => character.is_ascii_alphanumeric() || (character == '#' && read.is_empty()),
        Some("") => character.is_ascii_digit() || matches!(character, 'x' | 'X'),
        Some(number) if number.starts_with(['x', 'X']) => character.is_ascii_hexdigit(),
        Some(_) => character.is_ascii_digit(),
    }
}

impl Address {
    pub(super) const fn start() -> Self {
        Self {
            at: At::Start(String::new()),
            reference: None,
        }
    }

    /// Whether a value here could end a character reference that decides what the address is.
    pub(super) const fn refers(&self) -> bool {
        self.reference.is_some() && matches!(self.at, At::Start(_) | At::Open)
    }

    /// Reads a character of the template; `set` in a `srcset`.
    pub(super) fn step(&mut self, character: char, set: bool) -> Option<Fault> {
        let mut fault = None;
        if let Some(read) = &mut self.reference {
            if refers(read, character) {
                read.push(character);
                return None;
            }
            fault = self.referred(character == ';', set);
            if character == ';' {
                return fault;
            }
        }
        if character == '&' {
            self.reference = Some(String::new());
            return fault;
        }
        fault.or(self.plain(character, set))
    }

    /// The end of a character reference, which a `;` `ended` or not. A number is what it stands for; of the
    /// names, only `amp` is known, and one without `;` is never a `:`.
    pub(super) fn referred(&mut self, ended: bool, set: bool) -> Option<Fault> {
        let read = self.reference.take()?;
        if let Some(number) = read.strip_prefix('#') {
            let character = numbered(number);
            // A space in front of a scheme is kept, so that no value is taken for the start of the address.
            if let (At::Start(letters), ' ', false) = (&mut self.at, character, set) {
                letters.push(' ');
                return None;
            }
            return self.plain(character, set).map(|_| Fault::Reference);
        }
        if !ended || read == "amp" {
            return self.plain('&', set);
        }
        let open = self.at == At::Open;
        if open {
            self.at = At::Settled;
        } else if set || matches!(self.at, At::Start(_)) {
            self.at = At::Forbidden;
        }
        open.then_some(Fault::Reference)
    }

    fn plain(&mut self, character: char, set: bool) -> Option<Fault> {
        if set && character == ',' {
            self.at = At::Start(String::new());
            return None;
        }
        let begun = !matches!(&self.at, At::Start(letters) if letters.is_empty());
        if set && character.is_ascii_whitespace() {
            if begun {
                self.at = At::Descriptor;
            }
            return None;
        }
        match (&mut self.at, character) {
            (At::Start(_) | At::Open, '\t' | '\n' | '\r') => {}
            (At::Start(_) | At::Open, '/' | '?' | '#') => self.at = At::Settled,
            (At::Start(letters), ':') => {
                let permitted = SCHEMES.contains(&letters.as_str());
                self.at = if permitted {
                    At::Settled
                } else {
                    At::Forbidden
                };
            }
            (At::Start(letters), _) => {
                if (begun || character > ' ') && letters.len() < LETTERS {
                    letters.push(character.to_ascii_lowercase());
                }
            }
            (At::Open, ':') => {
                self.at = At::Settled;
                return Some(Fault::Colon);
            }
            (At::Open | At::Settled | At::Forbidden | At::Descriptor, _) => {}
        }
        None
    }

    /// After a value.
    pub(super) fn shown(&mut self) {
        if matches!(self.at, At::Start(_)) {
            self.at = At::Open;
        }
    }

    /// Where two ways lead to that meet here, the less certain of both; `None` when only one of them is in a
    /// character reference that decides what the address is.
    pub(super) fn join(&self, other: &Self) -> Option<Self> {
        if self == other {
            return Some(self.clone());
        }
        if self.refers() || other.refers() {
            return None;
        }
        let at = match (&self.at, &other.at) {
            (At::Forbidden, _) | (_, At::Forbidden) => At::Forbidden,
            (one, another) if one == another => one.clone(),
            _ => At::Open,
        };
        let reference = None;
        Some(Self { at, reference })
    }
}

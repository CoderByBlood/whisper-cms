//! What may stand where in a form. A browser that meets an element elsewhere moves it, or ends the one around it.

use std::iter;

use super::read::{Attribute, Fault};
use super::{FormFault, Text, Within};
use crate::component::ComponentValue;
use crate::html::{AddressUse, PermittedHtml, candidates};
use crate::setting::SettingType;

/// The elements that stand in text.
const WORDS: [&str; 31] = [
    "a", "abbr", "b", "bdi", "bdo", "br", "cite", "code", "del", "dfn", "em", "i", "img", "input",
    "ins", "kbd", "mark", "q", "rp", "rt", "ruby", "s", "samp", "small", "span", "strong", "sub",
    "sup", "time", "u", "var",
];

/// What an element holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Holds {
    /// What the one around it holds.
    Same,
    /// Blocks and text.
    Blocks,
    /// Text, and elements for text.
    Words,
    /// Only certain elements, and no text.
    Parts,
}

/// What the element `name` holds.
fn holds(name: &str) -> Holds {
    match name {
        "a" | "del" | "ins" => Holds::Same,
        "colgroup" | "dl" | "menu" | "ol" | "table" | "tbody" | "tfoot" | "thead" | "tr" | "ul" => {
            Holds::Parts
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "pre" | "summary" => Holds::Words,
        _ if is_word(name) => Holds::Words,
        _ => Holds::Blocks,
    }
}

/// Whether the element `name` stands in text.
fn is_word(name: &str) -> bool {
    name == "wbr" || WORDS.contains(&name)
}

/// Whether the element `name` is always empty, and has no end tag.
pub(super) fn is_void(name: &str) -> bool {
    matches!(name, "br" | "col" | "hr" | "img" | "input" | "wbr")
}

/// The elements of which one must be directly around the element `name`; none if it stands anywhere.
fn only_in(name: &str) -> &'static [&'static str] {
    match name {
        "li" => &["ol", "ul"],
        "dd" | "dt" => &["dl"],
        "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => &["table"],
        "tr" => &["table", "tbody", "tfoot", "thead"],
        "td" | "th" => &["tr"],
        "col" => &["colgroup"],
        "rp" | "rt" => &["ruby"],
        "summary" => &["details"],
        "figcaption" => &["figure"],
        _ => &[],
    }
}

/// What can stand inside the elements `around`, the innermost first, in a component that stands in a sentence if
/// it is `inline`; and the element that decides it.
pub(super) fn place<'a>(
    around: impl Iterator<Item = &'a str>,
    inline: bool,
) -> (Holds, Option<&'a str>) {
    let mut around = around.map(|name| (holds(name), Some(name)));
    let decides = around.find(|(holds, _)| *holds != Holds::Same);
    let outside = if inline { Holds::Words } else { Holds::Blocks };
    decides.unwrap_or((outside, None))
}

/// Whether a component can stand inside the elements `around` of a body, the outermost first: one that is `inline`
/// wherever text can, any other only where blocks can.
///
/// ```
/// use domain::component::stands_in;
///
/// assert!(stands_in(["blockquote"].into_iter(), false));
/// assert!(!stands_in(["p"].into_iter(), false));
/// assert!(stands_in(["p"].into_iter(), true));
/// ```
pub fn stands_in<'a>(around: impl DoubleEndedIterator<Item = &'a str>, inline: bool) -> bool {
    match place(around.rev(), false).0 {
        Holds::Parts => false,
        Holds::Words => inline,
        Holds::Same | Holds::Blocks => true,
    }
}

/// The text of the form of a component with `values`, and what its parts may be.
pub(super) struct Rules<'a> {
    pub(super) values: &'a [ComponentValue],
    pub(super) permitted: PermittedHtml,
    pub(super) inline: bool,
}

/// What `within`, which `name` decides, is for a message.
fn within(name: Option<&str>, holds: Holds) -> Within {
    match (name, holds) {
        (None, _) => Within::Sentence,
        (Some(name), Holds::Words) => Within::Text(name.to_owned()),
        (Some(name), _) => Within::Element(name.to_owned()),
    }
}

impl Rules<'_> {
    /// What is wrong with the element `name` inside `around`, the innermost first.
    pub(super) fn element(&self, name: &str, around: &[&str]) -> Option<FormFault> {
        let element = name.to_owned();
        if !self.permitted.permits(name) {
            return Some(FormFault::Element(element));
        }
        let only = only_in(name);
        let parent = around.first();
        let (holds, decides) = place(around.iter().copied(), self.inline);
        if parent.is_some_and(|parent| only.contains(parent)) {
            None
        } else if holds == Holds::Parts {
            let within = within(decides, holds);
            Some(FormFault::Misplaced { element, within })
        } else if !only.is_empty() {
            Some(FormFault::Only { element, only })
        } else if holds == Holds::Words && !is_word(name) {
            let within = within(decides, holds);
            Some(FormFault::Misplaced { element, within })
        } else if name == "a" && around.contains(&"a") {
            let within = Within::Element(element.clone());
            Some(FormFault::Misplaced { element, within })
        } else {
            None
        }
    }

    /// What is wrong with text inside `around`.
    pub(super) fn text(&self, around: &[&str]) -> Option<FormFault> {
        let (holds, decides) = place(around.iter().copied(), self.inline);
        let name = decides.filter(|_| holds == Holds::Parts)?;
        Some(FormFault::NoText(name.to_owned()))
    }

    /// What is wrong with the inside in `around`.
    pub(super) fn inside(&self, around: &[&str]) -> Option<FormFault> {
        let (holds, decides) = place(around.iter().copied(), self.inline);
        let blocks = holds == Holds::Words && !self.inline;
        self.text(around)
            .or_else(|| blocks.then(|| FormFault::InsideInText(within(decides, holds))))
    }

    /// The type of the value `name`, if there is one.
    pub(super) fn of(&self, name: &str) -> Result<SettingType, FormFault> {
        let value = self.values.iter().find(|one| one.name().as_str() == name);
        value
            .map(ComponentValue::of)
            .ok_or_else(|| FormFault::NoValue(name.to_owned()))
    }

    /// What is wrong with showing the value `name`, with the codes of a `date`.
    pub(super) fn shown(&self, name: &str, date: Option<&str>) -> Result<(), FormFault> {
        let of = self.of(name)?;
        match date {
            Some(_) if of != SettingType::Date => Err(FormFault::NotADate(name.to_owned())),
            Some(codes) => {
                let some = jiff::Timestamp::UNIX_EPOCH.to_zoned_datetime(jiff::tz::TimeZone::UTC);
                let shown = jiff::fmt::strtime::format(codes, &some);
                shown.map(drop).map_err(|_| FormFault::Format)
            }
            None if of == SettingType::Boolean => Err(FormFault::NoWords(name.to_owned())),
            None => Ok(()),
        }
    }

    /// What is wrong with comparing the value `name` with `text`.
    pub(super) fn compared(&self, name: &str, text: &str) -> Result<(), FormFault> {
        let value = self.values.iter().find(|one| one.name().as_str() == name);
        let rules = value.map(|value| value.field().single().rules());
        match self.of(name)? {
            SettingType::Text => Ok(()),
            SettingType::Choice
                if rules.is_some_and(|rules| rules.values.iter().any(|one| one == text)) =>
            {
                Ok(())
            }
            SettingType::Choice => Err(FormFault::Never {
                name: name.to_owned(),
                text: text.to_owned(),
            }),
            _ => Err(FormFault::NotCompared(name.to_owned())),
        }
    }

    /// Everything that is wrong with `attributes` of the element `name`, each at its place in the tag.
    pub(super) fn attributes(&self, name: &str, attributes: &[Attribute]) -> Vec<Fault> {
        let has = |wanted: &str| attributes.iter().find(|(_, found, _)| found == wanted);
        let is_box = |(_, _, value): &Attribute| *value == [Text::Written("checkbox".to_owned())];
        let is_task = has("disabled").is_some() && has("type").is_some_and(is_box);
        let input = (name == "input" && !is_task).then_some((0, FormFault::Input));
        let twice = attributes.iter().enumerate().filter(|(at, (_, found, _))| {
            let mut before = attributes.iter().take(*at);
            before.any(|(_, other, _)| other == found)
        });
        let twice = twice.map(|(_, (at, found, _))| (*at, FormFault::Twice(found.clone())));
        let each = attributes.iter().filter_map(|(at, attribute, value)| {
            let checked = self.attribute(name, attribute, value);
            checked.err().map(|fault| (*at, fault))
        });
        let has_text = |value: &[Text]| {
            let is_given = |name: &str| {
                let value = self.values.iter().find(|one| one.name().as_str() == name);
                value.is_none_or(|value| value.about().required || value.default().is_some())
            };
            value.is_empty() || { value.iter() }.any(|part| match part {
                Text::Written(text) => text.is_empty() || !text.trim().is_empty(),
                Text::Value(name, _) => is_given(name),
            })
        };
        let no_text = name == "img" && !has("alt").is_some_and(|(_, _, value)| has_text(value));
        let no_text = no_text.then(|| (has("alt").map_or(0, |(at, ..)| *at), FormFault::NoAlt));
        input
            .into_iter()
            .chain(no_text)
            .chain(twice)
            .chain(each)
            .collect()
    }

    /// Checks the `attribute` with `value` of the element `name`.
    fn attribute(&self, name: &str, attribute: &str, value: &[Text]) -> Result<(), FormFault> {
        let refused = || FormFault::Attribute {
            element: name.to_owned(),
            attribute: attribute.to_owned(),
        };
        let used = PermittedHtml::address_use(attribute);
        let written: Option<String> = { value.iter() }
            .map(|part| match part {
                Text::Written(text) => Some(text.as_str()),
                Text::Value(..) => None,
            })
            .collect();
        // Two items with the same component would have the same identifier.
        if attribute == "id" {
            return Err(refused());
        }
        if let Some(written) = written {
            return if !self.permitted.permits_attribute(name, attribute, &written) {
                Err(refused())
            } else if used.is_some_and(|used| !leads(attribute, &written, used)) {
                Err(FormFault::Address(attribute.to_owned()))
            } else {
                Ok(())
            };
        }
        // No attribute that only has certain values has this one.
        if !self.permitted.permits_attribute(name, attribute, "x") {
            let limited = self.permitted.attributes(name).any(|one| one == attribute);
            return Err(if limited {
                FormFault::Limited(attribute.to_owned())
            } else {
                refused()
            });
        }
        if attribute == "srcset" {
            return Err(FormFault::Limited(attribute.to_owned()));
        }
        let whole = match value {
            [Text::Value(name, None)] => Some(self.of(name)?),
            _ => None,
        };
        let needed = used.map(|used| match used {
            AddressUse::Link => SettingType::Address,
            AddressUse::Load => SettingType::Media,
        });
        match needed {
            Some(of) if whole == Some(of) => Ok(()),
            Some(of) => Err(FormFault::Whole {
                attribute: attribute.to_owned(),
                of: of.as_str(),
            }),
            None if whole.is_some() => Ok(()),
            None => value.iter().try_for_each(|part| match part {
                Text::Written(_) => Ok(()),
                Text::Value(name, date) => self.shown(name, date.as_deref()),
            }),
        }
    }
}

/// Whether `written`, in `attribute`, leads to the same place from every page.
fn leads(attribute: &str, written: &str, used: AddressUse) -> bool {
    let all: Vec<&str> = if attribute == "srcset" {
        candidates(written)
            .into_iter()
            .map(|(one, _)| one)
            .collect()
    } else {
        iter::once(written).collect()
    };
    all.into_iter()
        .all(|address| used.accepts(address) && !address.starts_with('#'))
}

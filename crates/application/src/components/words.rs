//! What a component is, in words for people.

use domain::component::ComponentValue;
use domain::setting::SettingType;

/// `names` as a sentence lists what one can choose from: `a`, `a or b`, or `a, b, or c`.
pub(super) fn one_of(names: &[String]) -> String {
    match names {
        [first, second] => format!("{first} or {second}"),
        [first @ .., last] if !first.is_empty() => format!("{}, or {last}", first.join(", ")),
        _ => names.concat(),
    }
}

/// What `value` can be: `whole number, from 1 to 100`.
#[must_use]
pub fn allowed(value: &ComponentValue) -> String {
    let rules = value.field().single().rules();
    let kind = match value.of() {
        SettingType::Integer => "whole number".to_owned(),
        SettingType::Decimal => "number".to_owned(),
        SettingType::Boolean => "`true` or `false`".to_owned(),
        SettingType::Choice => one_of(&rules.values),
        SettingType::Date => "date and time in UTC, such as `2026-12-26T18:00:00Z`".to_owned(),
        SettingType::Address => "address, as of a link".to_owned(),
        SettingType::Media => "file in `media/`, medium of a library such as `library:photos/a.jpg`, or `https://` address, as of an image".to_owned(),
        _ => "text".to_owned(),
    };
    let limits = |from: Option<String>, to: Option<String>, unit: &str| match (from, to) {
        (Some(from), Some(to)) => format!(", from {from} to {to}{unit}"),
        (Some(from), None) => format!(", from {from}{unit}"),
        (None, Some(to)) => format!(", up to {to}{unit}"),
        (None, None) => String::new(),
    };
    let written = |limit: &Option<_>| limit.as_ref().map(ToString::to_string);
    let length = |limit: Option<usize>| limit.map(|limit| limit.to_string());
    let values = limits(written(&rules.min), written(&rules.max), "");
    let lengths = limits(
        length(rules.min_length),
        length(rules.max_length),
        " characters",
    );
    format!("{kind}{values}{lengths}")
}

//! The filters, tests, and functions of templates (research R11, `domain::template::FILTERS`).

use std::borrow::Cow;
use std::sync::Arc;

use domain::template::TemplateLimits;
use minijinja::value::{Value, ValueKind};
use minijinja::{Environment, Error, ErrorKind, State};

use crate::escape::{charge, css, percent, text};
use crate::object::{ASSETS, Addresses, Html, Pair, ZONE, Zone};
use crate::picture::picture;

/// The most decimals that `number` shows.
const DECIMALS: usize = 20;

/// Adds the filters, tests, `range`, and `__asset` to `environment`.
pub(crate) fn register(environment: &mut Environment<'_>) {
    environment.add_filter("default", default);
    environment.add_filter("length", length);
    environment.add_filter("lower", |state: &State<'_, '_>, value: &Value| {
        changed(state, value, |text| {
            in_place(text, str::make_ascii_lowercase, str::to_lowercase)
        })
    });
    environment.add_filter("upper", |state: &State<'_, '_>, value: &Value| {
        changed(state, value, |text| {
            in_place(text, str::make_ascii_uppercase, str::to_uppercase)
        })
    });
    environment.add_filter("trim", |state: &State<'_, '_>, value: &Value| {
        changed(state, value, |text| text.trim().to_owned())
    });
    environment.add_filter("truncate", truncate);
    environment.add_filter("join", join);
    environment.add_filter("first", |value: &Value| end(value, true));
    environment.add_filter("last", |value: &Value| end(value, false));
    environment.add_filter("items", items);
    environment.add_filter("date", date);
    environment.add_filter("rss_date", |state: &State<'_, '_>, value: &Value| {
        utc(state, value, "%a, %d %b %Y %H:%M:%S +0000")
    });
    environment.add_filter("atom_date", |state: &State<'_, '_>, value: &Value| {
        utc(state, value, "%Y-%m-%dT%H:%M:%SZ")
    });
    environment.add_filter("number", number);
    environment.add_filter("urlencode", |state: &State<'_, '_>, value: &Value| {
        changed(state, value, |text| percent(&text, b"-._~"))
    });
    environment.add_filter("css", css);
    environment.add_filter("picture", picture);
    environment.add_filter("file_size", file_size);
    environment.add_filter("escape", Value::clone);
    environment.add_filter("e", Value::clone);
    environment.add_test("defined", |value: &Value| !value.is_undefined());
    environment.add_test("undefined", Value::is_undefined);
    environment.add_test("none", Value::is_none);
    environment.add_test("empty", empty);
    environment.add_test("even", |value: &Value| {
        value.as_i64().is_some_and(|number| number % 2 == 0)
    });
    environment.add_test("odd", |value: &Value| {
        value.as_i64().is_some_and(|number| number % 2 != 0)
    });
    environment.add_test("in", within);
    environment.add_function("range", range);
    environment.add_function("__asset", asset);
}

/// The error of a value of the wrong kind.
pub(crate) fn wrong(what: &str) -> Error {
    Error::new(
        ErrorKind::InvalidOperation,
        format!("{what} is not of the kind that this needs"),
    )
}

/// The text of a value that has one: text, a number, true or false, cleaned HTML, or nothing.
pub(crate) fn textual(value: &Value) -> Result<Cow<'_, str>, Error> {
    match value.kind() {
        ValueKind::Seq | ValueKind::Map | ValueKind::Iterable | ValueKind::Bytes => {
            Err(wrong("a list or fields"))
        }
        ValueKind::Plain if value.downcast_object_ref::<Html>().is_none() => {
            Err(wrong("this value"))
        }
        _ => Ok(text(value)),
    }
}

/// Whether a value is missing, `none`, or empty.
fn empty(value: &Value) -> bool {
    value.is_undefined()
        || value.is_none()
        || value
            .downcast_object_ref::<Html>()
            .map_or(value.len() == Some(0), |html| html.as_str().is_empty())
}

fn default(value: Value, other: Value) -> Value {
    if empty(&value) { other } else { value }
}

fn length(value: &Value) -> Result<Value, Error> {
    let count = match value.downcast_object_ref::<Html>() {
        Some(html) => Some(html.as_str().chars().count()),
        None if value.is_undefined() || value.is_none() => Some(0),
        None => value.len(),
    };
    count
        .map(Value::from)
        .ok_or_else(|| wrong("a number or true or false"))
}

fn changed(
    state: &State<'_, '_>,
    value: &Value,
    change: impl Fn(Cow<'_, str>) -> String,
) -> Result<Value, Error> {
    let changed = change(textual(value)?);
    charge(state, changed.len()).map(|()| Value::from(changed))
}

/// `text` changed by `ascii` where it is, if it has only ASCII, and else a new one by `any`.
fn in_place(text: Cow<'_, str>, ascii: impl Fn(&mut str), any: impl Fn(&str) -> String) -> String {
    if text.is_ascii() {
        let mut text = text.into_owned();
        ascii(&mut text);
        text
    } else {
        any(&text)
    }
}

fn truncate(state: &State<'_, '_>, value: &Value, most: usize) -> Result<Value, Error> {
    changed(state, value, |text| {
        if text.chars().count() <= most {
            text.into_owned()
        } else {
            let kept: String = text.chars().take(most.saturating_sub(1)).collect();
            if most == 0 {
                kept
            } else {
                format!("{kept}…")
            }
        }
    })
}

/// The items of a list, or the characters of text; nothing for a missing value.
fn items_of(value: &Value) -> Result<Vec<Value>, Error> {
    if value.is_undefined() || value.is_none() {
        return Ok(Vec::new());
    }
    match value.kind() {
        ValueKind::Seq | ValueKind::Iterable | ValueKind::String => {
            value.try_iter().map(Iterator::collect)
        }
        _ => Err(wrong("this value")),
    }
}

fn join(state: &State<'_, '_>, value: &Value, between: Option<&str>) -> Result<Value, Error> {
    let items = items_of(value)?;
    let texts = items
        .iter()
        .map(|item| textual(item).map(Cow::into_owned))
        .collect::<Result<Vec<_>, _>>()?;
    let joined = texts.join(between.unwrap_or_default());
    charge(state, joined.len() + 32 * texts.len()).map(|()| Value::from(joined))
}

fn end(value: &Value, first: bool) -> Result<Value, Error> {
    let items = items_of(value)?;
    let item = if first { items.first() } else { items.last() };
    Ok(item.cloned().unwrap_or_default())
}

fn items(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    if value.is_undefined() || value.is_none() {
        return Ok(Value::from(Vec::<Value>::new()));
    }
    if value.kind() != ValueKind::Map {
        return Err(wrong("a value that is not fields"));
    }
    let mut keys: Vec<Value> = value.try_iter().map_or_default(Iterator::collect);
    keys.sort();
    let pairs = keys
        .into_iter()
        .map(|key| {
            let item = value.get_item(&key).unwrap_or_default();
            Value::from_object(Pair(key, item))
        })
        .collect::<Vec<_>>();
    charge(state, 64 * pairs.len()).map(|()| Value::from(pairs))
}

/// The date `value` with `format` in the site's time zone.
fn date(state: &State<'_, '_>, value: &Value, format: &str) -> Result<Value, Error> {
    let zone = state
        .lookup(ZONE)
        .and_then(|zone| zone.downcast_object::<Zone>())
        .map_or(jiff::tz::TimeZone::UTC, |zone: Arc<Zone>| zone.0.clone());
    dated(state, value, format, zone)
}

/// The date `value` with `format` in UTC, as formats that machines read need it.
fn utc(state: &State<'_, '_>, value: &Value, format: &str) -> Result<Value, Error> {
    dated(state, value, format, jiff::tz::TimeZone::UTC)
}

/// The date `value` with `format` in `zone`; nothing for a missing one.
fn dated(
    state: &State<'_, '_>,
    value: &Value,
    format: &str,
    zone: jiff::tz::TimeZone,
) -> Result<Value, Error> {
    if value.is_undefined() || value.is_none() {
        return Ok(Value::from(""));
    }
    let written = textual(value)?;
    let moment: jiff::Timestamp = written
        .parse()
        .map_err(|_| wrong("a date that is not RFC 3339"))?;
    let shown = jiff::fmt::strtime::format(format, &moment.to_zoned_datetime(zone))
        .map_err(|_| wrong("a format of `date`"))?;
    charge(state, shown.len()).map(|()| Value::from(shown))
}

fn number(state: &State<'_, '_>, value: &Value, decimals: Option<usize>) -> Result<Value, Error> {
    if value.is_undefined() || value.is_none() {
        return Ok(Value::from(""));
    }
    let decimals = decimals.unwrap_or_default();
    if decimals > DECIMALS || !value.is_number() {
        return Err(wrong("a value that is not a number, or too many decimals,"));
    }
    let shown = match value.as_i64() {
        Some(whole) if value.is_integer() && decimals == 0 => whole.to_string(),
        Some(whole) if value.is_integer() => format!("{whole}.{}", "0".repeat(decimals)),
        _ => format!(
            "{:.*}",
            decimals,
            f64::try_from(value.clone()).unwrap_or_default()
        ),
    };
    charge(state, shown.len()).map(|()| Value::from(shown))
}

/// A number of bytes as people say it, in units of a thousand: `59 B`, `12 KB`, `2.5 MB`.
fn file_size(state: &State<'_, '_>, value: &Value) -> Result<Value, Error> {
    if value.is_undefined() || value.is_none() {
        return Ok(Value::from(""));
    }
    let bytes = value
        .is_integer()
        .then(|| u64::try_from(value.clone()).ok());
    let bytes = bytes.flatten();
    let bytes = bytes.ok_or_else(|| wrong("a value that is not a whole number of bytes"))?;
    let tenths = |unit: u64| {
        let all = bytes / (unit / 10);
        format!("{}.{}", all / 10, all % 10)
    };
    let shown = match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        1_000_000..1_000_000_000 => format!("{} MB", tenths(1_000_000)),
        _ => format!("{} GB", tenths(1_000_000_000)),
    };
    charge(state, shown.len()).map(|()| Value::from(shown))
}

fn within(value: &Value, other: &Value) -> bool {
    match (value.as_str(), other.as_str()) {
        (Some(part), Some(whole)) => whole.contains(part),
        _ => other
            .try_iter()
            .is_ok_and(|mut items| items.any(|item| item == *value)),
    }
}

/// The address of the asset `name`, which the guard found among those of the theme; nothing when the
/// rendering was not given it.
fn asset(state: &State<'_, '_>, name: &str) -> Value {
    let address = state
        .lookup(ASSETS)
        .and_then(|assets| assets.downcast_object::<Addresses>())
        .and_then(|assets: Arc<Addresses>| assets.0.get(name).map(Value::from));
    address.unwrap_or_default()
}

/// `range(n)` is 0 to `n` − 1, and `range(a, b)` is `a` to `b` − 1, of at most
/// [`TemplateLimits::RANGE`] numbers.
fn range(first: i64, second: Option<i64>) -> Result<Value, Error> {
    let (start, stop) = second.map_or((0, first), |stop| (first, stop));
    let count = stop.saturating_sub(start);
    if count > i64::try_from(TemplateLimits::RANGE).unwrap_or(i64::MAX) {
        return Err(Error::new(
            ErrorKind::OutOfFuel,
            "a range has more than 10,000 numbers",
        ));
    }
    Ok(Value::from((start..stop).collect::<Vec<i64>>()))
}

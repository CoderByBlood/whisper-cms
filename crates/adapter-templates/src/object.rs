//! The values of a context as the engine's values (research R4).

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use application::templates::RenderSettings;
use domain::template::Value;
use domain::theme::AssetAddresses;
use minijinja::value::{Enumerator, Object, ObjectRepr};

/// The name under which the time zone of a rendering is kept; templates cannot reach names that
/// begin with `__`.
pub(crate) const ZONE: &str = "__zone";

/// The name under which the addresses of the theme's assets are kept.
pub(crate) const ASSETS: &str = "__assets";

/// HTML that WhisperCMS cleaned or wrote, shared with the context. Only the formatter of text outputs it
/// unchanged; anywhere else it is its text, and it is escaped as text is.
#[derive(Debug)]
pub(crate) struct Html(Arc<str>);

impl Html {
    /// `html`, which this crate wrote with everything from outside escaped.
    pub(crate) fn written(html: String) -> minijinja::Value {
        minijinja::Value::from_object(Self(html.into()))
    }

    /// The HTML as text.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The HTML as text, shared.
    pub(crate) fn shared(&self) -> Arc<str> {
        Arc::clone(&self.0)
    }
}

impl Object for Html {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn is_true(self: &Arc<Self>) -> bool {
        !self.0.is_empty()
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A list of the context, read where it is.
#[derive(Debug)]
struct List(Arc<[Value]>);

impl Object for List {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Seq
    }

    fn get_value(self: &Arc<Self>, key: &minijinja::Value) -> Option<minijinja::Value> {
        key.as_usize().and_then(|at| self.0.get(at)).map(convert)
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Seq(self.0.len())
    }
}

/// Fields of the context, read where they are.
#[derive(Debug)]
struct Fields(Arc<BTreeMap<String, Value>>);

impl Object for Fields {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Map
    }

    fn get_value(self: &Arc<Self>, key: &minijinja::Value) -> Option<minijinja::Value> {
        key.as_str().and_then(|name| self.get_value_by_str(name))
    }

    fn get_value_by_str(self: &Arc<Self>, name: &str) -> Option<minijinja::Value> {
        self.0.get(name).map(convert)
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Values(
            self.0
                .keys()
                .map(|name| minijinja::Value::from(name.as_str()))
                .collect(),
        )
    }

    fn enumerator_len(self: &Arc<Self>) -> Option<usize> {
        Some(self.0.len())
    }
}

/// A key and its value, which the `items` filter gives: `for key, value in fields|items` unpacks it,
/// and `item.key` and `item.value` read it.
#[derive(Debug)]
pub(crate) struct Pair(pub(crate) minijinja::Value, pub(crate) minijinja::Value);

impl Object for Pair {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Seq
    }

    fn get_value(self: &Arc<Self>, key: &minijinja::Value) -> Option<minijinja::Value> {
        match (key.as_str(), key.as_i64()) {
            (Some("key"), _) | (_, Some(0)) => Some(self.0.clone()),
            (Some("value"), _) | (_, Some(1)) => Some(self.1.clone()),
            _ => None,
        }
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Seq(2)
    }
}

/// The time zone in which dates are shown.
#[derive(Debug)]
pub(crate) struct Zone(pub(crate) jiff::tz::TimeZone);

/// Only the `date` filter reads it, by a name that templates cannot write.
impl Object for Zone {}

/// The addresses of the theme's assets.
#[derive(Debug)]
pub(crate) struct Addresses(pub(crate) AssetAddresses);

/// Only the function `asset` reads it, by a name that templates cannot write.
impl Object for Addresses {}

/// `value` as the engine's value, which reads it where it is: text, lists, fields, and HTML are
/// shared, not copied.
pub(crate) fn convert(value: &Value) -> minijinja::Value {
    match value {
        Value::Text(text) => minijinja::Value::from(Arc::clone(text)),
        Value::Integer(number) => minijinja::Value::from(*number),
        Value::Decimal(number) => minijinja::Value::from(number.get()),
        Value::Bool(truth) => minijinja::Value::from(*truth),
        Value::List(items) => minijinja::Value::from_object(List(Arc::clone(items))),
        Value::Fields(fields) => minijinja::Value::from_object(Fields(Arc::clone(fields))),
        Value::Html(html) => minijinja::Value::from_object(Html(html.shared())),
    }
}

/// The root of a rendering: the fields of `context`, the time zone, and the addresses of assets. A context that is not
/// fields gives no names. Its own fields are the engine's values once for the rendering, since
/// templates read them most; what they hold is read where it is.
pub(crate) fn root(context: &Value, settings: &RenderSettings<'_>) -> minijinja::Value {
    let none = BTreeMap::new();
    let fields = match context {
        Value::Fields(fields) => fields.as_ref(),
        _ => &none,
    };
    let mut root: BTreeMap<minijinja::Value, minijinja::Value> = fields
        .iter()
        // Templates cannot name these, and they must not take the place of the guard's functions.
        .filter(|(name, _)| !name.starts_with("__"))
        .map(|(name, value)| (minijinja::Value::from(name.as_str()), convert(value)))
        .collect();
    root.insert(
        minijinja::Value::from(ZONE),
        minijinja::Value::from_object(Zone(settings.time_zone.zone())),
    );
    root.insert(
        minijinja::Value::from(ASSETS),
        minijinja::Value::from_object(Addresses(settings.assets.clone())),
    );
    minijinja::Value::from_object(root)
}

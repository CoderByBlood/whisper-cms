//! Events that plugins define for each other: [`event!`](crate::event), which makes a type for one, and
//! what sends and reads it (specs/081-plugin-events contracts/sdk.md).

use std::fmt;

use serde_json::{Map, Value};

use crate::ReadError;

/// Defines a type for an event of plugins: one of this plugin, which it can
/// [emit](crate::Host::emit), or one of another plugin, which this one listens to.
///
/// Its fields are the event's values, each a `String`, an `i64`, an `f64`, a `bool`, a `Vec` of one of
/// these, or an `Option` of any of them for a value that may be missing. The comment above the type
/// tells others what the event means. A name is of lower-case letters, digits, and `-`, in parts that
/// are joined by `.`; the name of a field may also have `_`.
///
/// ```
/// use whispercms::{ContentResolved, Host, PluginEvent, Recorder};
///
/// whispercms::event! {
///     /// A visitor looks at a product.
///     pub struct ProductViewed = "product.viewed" {
///         pub product: String,
///         pub price: f64,
///         pub tags: Vec<String>,
///         pub note: Option<String>,
///     }
/// }
///
/// fn on_content(content: &ContentResolved, host: &impl Host) {
///     let _ = host.emit(&ProductViewed {
///         product: content.address.clone(),
///         price: 12.5,
///         ..ProductViewed::default()
///     });
/// }
///
/// whispercms::plugin! {
///     content_resolved: on_content,
///     emits: [ProductViewed],
/// }
///
/// let host = Recorder::new();
/// let content = ContentResolved { address: "/mug/".to_owned(), ..ContentResolved::default() };
/// on_content(&content, &host);
/// assert_eq!(host.emitted::<ProductViewed>()[0].product, "/mug/");
/// assert_eq!(ProductViewed::NAME, "product.viewed");
/// ```
///
/// A plugin that listens gives the event's full name, and only the values that it uses:
///
/// ```
/// use whispercms::{Host, PluginEvent, Recorder};
///
/// whispercms::event! {
///     pub struct ProductViewed = "acme/shop:product.viewed" { pub product: String }
/// }
///
/// fn on_viewed(viewed: &ProductViewed, host: &impl Host) {
///     let _ = host.info(&viewed.product);
/// }
///
/// whispercms::plugin! {
///     events: [ProductViewed => on_viewed],
/// }
///
/// let host = Recorder::new();
/// on_viewed(&ProductViewed::from_json(br#"{"product":"/mug/"}"#)?, &host);
/// assert_eq!(host.lines()[0].1, "/mug/");
/// # Ok::<(), whispercms::ReadError>(())
/// ```
///
/// Another type of value does not compile (E0277):
///
/// ```compile_fail,E0277
/// whispercms::event! {
///     pub struct ProductViewed = "product.viewed" { pub price: f32 }
/// }
/// ```
///
/// Nor does a name that no event can have (E0080), nor one that no value can have:
///
/// ```compile_fail,E0080
/// whispercms::event! {
///     pub struct ProductViewed = "Product viewed" { pub price: f64 }
/// }
/// ```
///
/// ```compile_fail,E0080
/// #![allow(non_snake_case)]
/// whispercms::event! {
///     pub struct ProductViewed = "product.viewed" { pub Price: f64 }
/// }
/// ```
///
/// Only what `plugin!` lists in `emits` can be emitted (E0277), and nothing of another plugin (E0080):
///
/// ```compile_fail,E0277
/// whispercms::event! {
///     pub struct ProductViewed = "product.viewed" { pub price: f64 }
/// }
///
/// fn on_start(host: &impl whispercms::Host) {
///     let _ = host.emit(&ProductViewed { price: 1.0 });
/// }
///
/// whispercms::plugin! { start: on_start }
/// ```
///
/// ```compile_fail,E0080
/// whispercms::event! {
///     pub struct ProductViewed = "acme/shop:product.viewed" { pub price: f64 }
/// }
///
/// whispercms::plugin! { emits: [ProductViewed] }
/// ```
///
/// A plugin does not listen to itself (E0080), and a handler takes the type that it is listed with
/// (E0308):
///
/// ```compile_fail,E0080
/// whispercms::event! {
///     pub struct ProductViewed = "product.viewed" { pub price: f64 }
/// }
///
/// fn on_viewed(_: &ProductViewed, _: &impl whispercms::Host) {}
///
/// whispercms::plugin! { events: [ProductViewed => on_viewed] }
/// ```
///
/// ```compile_fail,E0308
/// whispercms::event! {
///     pub struct ProductViewed = "acme/shop:product.viewed" { pub price: f64 }
/// }
///
/// fn on_viewed(_: &whispercms::SystemStarted, _: &impl whispercms::Host) {}
///
/// whispercms::plugin! { events: [ProductViewed => on_viewed] }
/// ```
#[macro_export]
macro_rules! event {
    (
        $(#[$($attribute:tt)*])*
        $visible:vis struct $event:ident = $name:literal {
            $($(#[$of_field:meta])* $field_visible:vis $field:ident : $value:ty),* $(,)?
        }
    ) => {
        $(#[$($attribute)*])*
        #[derive(Clone, Debug, Default, PartialEq)]
        $visible struct $event {
            $($(#[$of_field])* $field_visible $field: $value,)*
        }

        impl $crate::PluginEvent for $event {
            const NAME: &'static str = $name;
            const DECLARED: $crate::__private::Declared = $crate::__private::Declared {
                name: $name,
                about: &[$($crate::__whispercms_about!($($attribute)*)),*],
                values: &[$((
                    $crate::__private::value_name(stringify!($field)),
                    <$value as $crate::PluginValue>::TYPE,
                )),*],
            };

            fn from_values(values: &$crate::__private::Values) -> Result<Self, $crate::ReadError> {
                let _ = values;
                Ok(Self {
                    $($field: values.read($crate::__private::value_name(stringify!($field)))?,)*
                })
            }

            fn to_values(&self) -> $crate::__private::Values {
                #[allow(unused_mut)]
                let mut values = $crate::__private::Values::default();
                $(values.write($crate::__private::value_name(stringify!($field)), &self.$field);)*
                values
            }
        }

        const _: () = $crate::__private::check(&<$event as $crate::PluginEvent>::DECLARED);
    };
}

/// The text of a comment above an event's type, and nothing of another attribute.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_about {
    (doc = $text:literal) => {
        ::core::option::Option::Some($text)
    };
    ($($other:tt)*) => {
        ::core::option::Option::None
    };
}

mod sealed {
    /// Only the SDK decides which types values have.
    pub trait Sealed {}
}

/// A type that a value of an event of plugins can have.
#[diagnostic::on_unimplemented(
    message = "a value of an event cannot be `{Self}`",
    label = "use `String`, `i64`, `f64`, `bool`, a `Vec` of one of these, or an `Option` of any"
)]
pub trait PluginValue: sealed::Sealed + Sized {
    /// The type as a manifest has it, in the parts `text`, `[]`, and `?`.
    #[doc(hidden)]
    const TYPE: [&'static str; 3];

    /// Reads it from what the host sent.
    #[doc(hidden)]
    fn read(value: Option<&Value>) -> Result<Self, &'static str>;

    /// What is sent for it; `None` for one that is missing.
    #[doc(hidden)]
    fn write(&self) -> Option<Value>;
}

macro_rules! values {
    ($($value:ty = $kind:literal, $list:literal);* $(;)?) => {
        $(
            impl sealed::Sealed for $value {}
            impl PluginValue for $value {
                const TYPE: [&'static str; 3] = [$kind, $list, ""];

                fn read(value: Option<&Value>) -> Result<Self, &'static str> {
                    let value = value.ok_or("is missing")?;
                    serde_json::from_value(value.clone())
                        .or(Err(concat!("is not of the type `", $kind, $list, "`")))
                }

                fn write(&self) -> Option<Value> {
                    Some(Value::from(self.clone()))
                }
            }

            impl sealed::Sealed for Option<$value> {}
            impl PluginValue for Option<$value> {
                const TYPE: [&'static str; 3] = [$kind, $list, "?"];

                fn read(value: Option<&Value>) -> Result<Self, &'static str> {
                    value.map(|value| <$value>::read(Some(value))).transpose()
                }

                fn write(&self) -> Option<Value> {
                    self.as_ref().and_then(PluginValue::write)
                }
            }
        )*
    };
}

values! {
    String = "text", "";
    i64 = "integer", "";
    f64 = "number", "";
    bool = "boolean", "";
    Vec<String> = "text", "[]";
    Vec<i64> = "integer", "[]";
    Vec<f64> = "number", "[]";
    Vec<bool> = "boolean", "[]";
}

/// An event that a plugin defines for others. Only [`event!`](crate::event) makes types for them.
pub trait PluginEvent: Sized {
    /// Its name: `product.viewed` for one of this plugin, and `acme/shop:product.viewed` for one of
    /// another.
    const NAME: &'static str;

    /// What the manifest says of it.
    #[doc(hidden)]
    const DECLARED: Declared;

    /// It with these values.
    #[doc(hidden)]
    fn from_values(values: &Values) -> Result<Self, ReadError>;

    /// Its values.
    #[doc(hidden)]
    fn to_values(&self) -> Values;

    /// Reads it from its values in JSON, for tests of handlers. Values that it does not have are ignored.
    ///
    /// # Errors
    ///
    /// [`ReadError::Malformed`], naming the value, when one is missing or of another type.
    fn from_json(values: &[u8]) -> Result<Self, ReadError> {
        let values = serde_json::from_slice(values);
        let values = values.map_err(|_| malformed("it is not a JSON object".to_owned()))?;
        Self::from_values(&Values(values))
    }
}

/// An event that this plugin can emit: one that `plugin!` lists in `emits`, which alone implements this.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an event that this plugin emits",
    label = "list it in `whispercms::plugin!`: `emits: [{Self}]`"
)]
pub trait Emits: PluginEvent {}

/// What a manifest says of an event.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Declared {
    /// Its name.
    pub name: &'static str,
    /// The lines of the comment above it, and `None` for each other attribute.
    pub about: &'static [Option<&'static str>],
    /// The name of each value, and the parts of its type.
    pub values: &'static [(&'static str, [&'static str; 3])],
}

/// The values of an event.
#[doc(hidden)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(Map<String, Value>);

impl Values {
    /// The value called `name`.
    #[doc(hidden)]
    pub fn read<T: PluginValue>(&self, name: &str) -> Result<T, ReadError> {
        T::read(self.0.get(name)).map_err(|wrong| malformed(format!("{name} {wrong}")))
    }

    /// Adds the value called `name`, unless it is missing.
    #[doc(hidden)]
    pub fn write(&mut self, name: &str, value: &impl PluginValue) {
        self.0
            .extend(value.write().map(|value| (name.to_owned(), value)));
    }
}

fn malformed(reason: String) -> ReadError {
    ReadError::Malformed { reason }
}

/// The JSON by which the host is told of `event`.
pub fn message<E: PluginEvent>(event: &E) -> Vec<u8> {
    let Values(data) = event.to_values();
    let message = serde_json::json!({ "event": E::NAME, "data": data });
    message.to_string().into_bytes()
}

/// The event and the values that `message` tells of: what the host was given, or gives.
pub fn told(message: &[u8]) -> Result<(String, Values), ReadError> {
    let message: Value = serde_json::from_slice(message).unwrap_or_default();
    let event = message.get("event").and_then(Value::as_str);
    let data = message.get("data").and_then(Value::as_object);
    event
        .zip(data)
        .map(|(event, data)| (event.to_owned(), Values(data.clone())))
        .ok_or_else(|| malformed("it does not tell of an event of a plugin".to_owned()))
}

/// The name of the value that the field called `field` has: a keyword is written `r#type` in Rust.
#[doc(hidden)]
#[must_use]
pub const fn value_name(field: &'static str) -> &'static str {
    match field.as_bytes() {
        [b'r', b'#', ..] => field.split_at(2).1,
        _ => field,
    }
}

/// Whether the event is one of another plugin, by its name.
#[doc(hidden)]
#[must_use]
pub const fn of_another(event: &Declared) -> bool {
    let mut name = event.name.as_bytes();
    while let [byte, rest @ ..] = name {
        if *byte == b':' {
            return true;
        }
        name = rest;
    }
    false
}

/// Stops the compiler when the names of `event` are none that a manifest can have.
#[doc(hidden)]
pub const fn check(event: &Declared) {
    let mut name = event.name.as_bytes();
    if of_another(event) {
        // The publisher and the name of the plugin; the build checks more.
        let mut slashes = 0;
        while let [byte, rest @ ..] = name {
            name = rest;
            match *byte {
                b':' => break,
                b'/' => slashes += 1,
                other => assert!(
                    plain(other) || other == b'-',
                    "an event of another plugin is named as in `acme/shop:product.viewed`"
                ),
            }
        }
        assert!(
            slashes == 1,
            "an event of another plugin is named as in `acme/shop:product.viewed`"
        );
    }
    assert!(
        event.name.len() <= 200 && named(name, b'-', true),
        "the name of an event has parts of lower-case letters, digits, and `-`, each beginning with a \
         letter, joined by `.`"
    );
    let mut values = event.values;
    while let [(name, _), rest @ ..] = values {
        assert!(
            name.len() <= 50 && named(name.as_bytes(), b'_', false),
            "the name of a value has lower-case letters, digits, and `_`, beginning with a letter, and at \
             most 50 of them"
        );
        values = rest;
    }
    assert!(event.values.len() <= 50, "an event has at most 50 values");
}

const fn plain(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

/// Whether `name` has only lower-case letters, digits, and `also`, and begins with a letter; if it may
/// have `parts`, each of those that `.` separates.
const fn named(mut name: &[u8], also: u8, parts: bool) -> bool {
    let mut first = true;
    while let [byte, rest @ ..] = name {
        if *byte == b'.' && parts && !first {
            first = true;
        } else if first && !byte.is_ascii_lowercase() || !plain(*byte) && *byte != also {
            return false;
        } else {
            first = false;
        }
        name = rest;
    }
    !first
}

/// Why the host did not take an event.
///
/// ```
/// use whispercms::EmitRefusal;
///
/// assert_eq!(EmitRefusal::from_number(2), EmitRefusal::TooMany);
/// assert_eq!(EmitRefusal::from_number(99), EmitRefusal::Other(99));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EmitRefusal {
    /// It is not written as an event is.
    Malformed,
    /// The handler emitted 16, which is as many as it may.
    TooMany,
    /// It has more than 16 KB, or one of its values more than 4 KB.
    TooLarge,
    /// The plugin's manifest does not declare it.
    NotDeclared,
    /// Its values are not those that the manifest declares, or a number is not finite.
    Values,
    /// A reason that this version of the SDK does not know, by its number.
    Other(i32),
}

/// Every reason that has a name.
const KNOWN: [EmitRefusal; 5] = [
    EmitRefusal::Malformed,
    EmitRefusal::TooMany,
    EmitRefusal::TooLarge,
    EmitRefusal::NotDeclared,
    EmitRefusal::Values,
];

impl EmitRefusal {
    /// The reason with the number that the host gave.
    #[must_use]
    pub fn from_number(number: i32) -> Self {
        KNOWN
            .into_iter()
            .find(|known| known.number() == number)
            .unwrap_or(Self::Other(number))
    }

    /// Its number, which the host gives.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Malformed => 1,
            Self::TooMany => 2,
            Self::TooLarge => 3,
            Self::NotDeclared => 4,
            Self::Values => 5,
            Self::Other(number) => number,
        }
    }
}

impl fmt::Display for EmitRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("it is not written as an event is"),
            Self::TooMany => f.write_str("the handler emitted as many as it may"),
            Self::TooLarge => f.write_str("it, or one of its values, is too large"),
            Self::NotDeclared => f.write_str("the plugin's manifest does not declare it"),
            Self::Values => f.write_str("a value is not what the plugin's manifest declares"),
            Self::Other(number) => write!(f, "the host's reason has the number {number}"),
        }
    }
}

/// Why an event was not sent. It is no failure of the plugin, which may go on.
///
/// ```
/// use whispercms::{EmitError, EmitRefusal};
///
/// let error = EmitError::Refused(EmitRefusal::TooMany);
/// assert_eq!(error.to_string(), "the event is refused: the handler emitted as many as it may");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmitError {
    /// It is not one that the host takes.
    Refused(EmitRefusal),
    /// The site does not grant `emit-events`.
    Denied,
    /// Nothing can be emitted where it was: in `start`, or while handling an event of a plugin.
    OutOfPhase,
}

impl EmitError {
    /// The number that the host gives for it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) const fn number(self) -> i32 {
        match self {
            Self::Refused(refusal) => refusal.number(),
            Self::Denied => -2,
            Self::OutOfPhase => -1,
        }
    }

    /// What the host's `number` says of an event.
    pub(crate) fn result(number: i32) -> Result<(), Self> {
        match number {
            0 => Ok(()),
            -1 => Err(Self::OutOfPhase),
            -2 => Err(Self::Denied),
            other => Err(Self::Refused(EmitRefusal::from_number(other))),
        }
    }
}

impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => write!(f, "the event is refused: {refusal}"),
            Self::Denied => f.write_str("the site does not grant `emit-events`"),
            Self::OutOfPhase => f.write_str("no event can be emitted here"),
        }
    }
}

impl std::error::Error for EmitError {}

/// What the host would say of `message`, of which it took `before` in the same handler, as far as that can
/// be told without the plugin's manifest.
#[cfg(not(target_arch = "wasm32"))]
pub fn judge(message: &[u8], before: usize) -> Result<(String, Values), EmitRefusal> {
    if before >= 16 {
        return Err(EmitRefusal::TooMany);
    }
    let (event, values) = told(message).or(Err(EmitRefusal::Malformed))?;
    let Values(data) = &values;
    let nothing = |value: &Value| {
        let items = value.as_array().into_iter().flatten();
        value.is_null() || items.into_iter().any(Value::is_null)
    };
    let mut lengths = data.values().map(|value| value.to_string().len());
    if data.values().any(nothing) {
        // What JSON cannot say, such as a number that is not finite.
        Err(EmitRefusal::Values)
    } else if lengths.any(|length| length > 4 << 10)
        || Value::from(data.clone()).to_string().len() > 16 << 10
    {
        Err(EmitRefusal::TooLarge)
    } else {
        Ok((event, values))
    }
}

//! Settings of an extension, which a site gives values: [`setting!`](crate::setting), which makes a type for
//! one, and what reads it (specs/029-extension-configuration contracts/sdk.md).

use std::fmt;
use std::marker::PhantomData;

use serde_json::Value;

/// Declares a setting, which a site can give a value in its files, and makes a type for it.
///
/// ```
/// use whispercms::{Host, Recorder};
///
/// whispercms::setting! {
///     /// The currency of all prices.
///     pub Currency = "currency": choice { values: ["EUR", "USD"], required: true }
/// }
/// whispercms::setting! {
///     /// How many days a customer has to pay.
///     pub Days = "days": integer { min: 1, max: 90, default: 14 }
/// }
/// whispercms::setting! {
///     pub Note = "note": text
/// }
/// whispercms::setting! {
///     /// What sending costs.
///     pub struct Rate = "rates": group { max_count: 50 } {
///         /// Two letters, such as `AT`.
///         pub country: text { max_length: 2, required: true },
///         pub price: decimal { min: 0, default: 4.5 },
///     }
/// }
///
/// fn on_start(host: &impl Host) {
///     if let (Ok(days), Ok(currency)) = (host.setting(&Days), host.setting(&Currency)) {
///         let _ = host.info(&format!("{days} days to pay in {currency}"));
///     }
///     for rate in host.setting(&Rate).ok().flatten().unwrap_or_default() {
///         let _ = host.info(&format!("{}: {}", rate.country, rate.price));
///     }
/// }
///
/// whispercms::plugin! {
///     start: on_start,
///     settings: [Currency, Days, Note, Rate],
/// }
///
/// let rate = Rate { country: "AT".to_owned(), price: 6.9 };
/// let host = Recorder::new().with_setting(&Currency, "EUR").with_setting(&Rate, vec![rate]);
/// on_start(&host);
/// assert_eq!(host.lines()[0].1, "14 days to pay in EUR");
/// assert_eq!(host.lines()[1].1, "AT: 6.9");
/// assert_eq!(host.setting(&Note), Ok(None));
/// ```
///
/// After the name comes the type, and then its options, which are those of a manifest. The first
/// paragraph of the comment tells people what the setting does.
///
/// | Type | In Rust |
/// |------|---------|
/// | `text`, `long_text`, `choice`, `date`, `color`, `address`, `media` | `String` |
/// | `integer` | `i64` |
/// | `decimal` | `f64` |
/// | `boolean` | `bool` |
/// | any of these with `list: true` | a `Vec` of it |
/// | `group` | a `Vec` of the struct |
///
/// It is an `Option` unless the setting is `required` or has a `default`, and so is each field of a group.
/// Options have literals, or lists of them, as JSON has them too: `1000` and not `1_000`. The build checks them,
/// with the default, and names the setting that has a mistake.
///
/// A type that does not exist does not compile, nor does a group in a group:
///
/// ```compile_fail
/// whispercms::setting! { pub Days = "days": number }
/// ```
///
/// ```compile_fail
/// whispercms::setting! {
///     pub struct Rate = "rates": group { pub prices: group }
/// }
/// ```
///
/// Nor does a setting that needs a value and has a default:
///
/// ```compile_fail
/// whispercms::setting! { pub Days = "days": integer { required: true, default: 14 } }
/// ```
///
/// ```compile_fail
/// whispercms::setting! { pub Days = "days": integer { default: 14, min: 1, required: true } }
/// ```
///
/// Only what `plugin!` or `theme!` lists in `settings` can be read (E0277):
///
/// ```compile_fail,E0277
/// whispercms::setting! { pub Days = "days": integer }
///
/// fn on_start(host: &impl whispercms::Host) {
///     let _ = host.setting(&Days);
/// }
///
/// whispercms::plugin! { start: on_start }
/// ```
///
/// A value of another type does not fit (E0308):
///
/// ```compile_fail,E0308
/// # use whispercms::Host;
/// whispercms::setting! { pub Days = "days": integer { default: 14 } }
/// whispercms::plugin! { settings: [Days] }
///
/// let days: Result<String, _> = whispercms::Recorder::new().setting(&Days);
/// ```
#[macro_export]
macro_rules! setting {
    (
        $(#[$($attribute:tt)*])*
        $visible:vis struct $entry:ident = $name:literal : group { $($options:tt)* } { $($fields:tt)* }
    ) => {
        $crate::__whispercms_group!(
            [$([$($attribute)*])*] $visible $entry $name { $($options)* } $($fields)*
        );
    };
    (
        $(#[$($attribute:tt)*])*
        $visible:vis struct $entry:ident = $name:literal : group { $($fields:tt)* }
    ) => {
        $crate::__whispercms_group!([$([$($attribute)*])*] $visible $entry $name {} $($fields)*);
    };
    (
        $(#[$($attribute:tt)*])*
        $visible:vis $setting:ident = $name:literal : $of:ident $({ $($options:tt)* })?
    ) => {
        $(#[$($attribute)*])*
        #[derive(Clone, Copy, Debug)]
        $visible struct $setting;

        impl $crate::Setting for $setting {
            type Value = $crate::__whispercms_setting_value!(
                [$crate::__private::types::$of] [] [] $($($options)*)?
            );
            const NAME: &'static str = $name;
            const DECLARED: $crate::__private::DeclaredSetting =
                $crate::__private::DeclaredSetting {
                    name: $name,
                    about: &[$($crate::__whispercms_about!($($attribute)*)),*],
                    of: stringify!($of),
                    options: $crate::__whispercms_setting_options!([] $($($options)*)?),
                    fields: &[],
                };
        }

        impl $crate::SettingKey for $setting {
            type Setting = Self;
        }
    };
}

/// The struct for the entries of a group, and the setting.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_group {
    (
        [$([$($attribute:tt)*])*] $visible:vis $entry:ident $name:literal { $($options:tt)* }
        $(
            $(#[$($of_field:tt)*])*
            $field_visible:vis $field:ident : $of:ident $({ $($rules:tt)* })?
        ),* $(,)?
    ) => {
        $(#[$($attribute)*])*
        #[derive(Clone, Debug, Default, PartialEq)]
        $visible struct $entry {
            $(
                $(#[$($of_field)*])*
                $field_visible $field: $crate::__whispercms_setting_value!(
                    [$crate::__private::types::$of] [] [] $($($rules)*)?
                ),
            )*
        }

        /// The group of these entries, for reading it.
        #[allow(non_upper_case_globals, dead_code)]
        $visible const $entry: $crate::Entries<$entry> = $crate::Entries::NEW;

        impl $crate::SettingValue for $entry {
            fn read(
                value: ::core::option::Option<&$crate::__private::Json>,
            ) -> ::core::option::Option<Self> {
                let entry = value?.as_object()?;
                let _ = entry;
                ::core::option::Option::Some(Self {
                    $($field: $crate::SettingValue::read(
                        entry.get($crate::__private::value_name(stringify!($field))),
                    )?,)*
                })
            }

            fn write(&self) -> ::core::option::Option<$crate::__private::Json> {
                let fields = [$((
                    $crate::__private::value_name(stringify!($field)),
                    $crate::SettingValue::write(&self.$field),
                ),)*];
                ::core::option::Option::Some($crate::__private::object(&fields))
            }
        }

        impl $crate::Setting for $entry {
            type Value = $crate::__whispercms_setting_value!([$entry] [list] [] $($options)*);
            const NAME: &'static str = $name;
            const DECLARED: $crate::__private::DeclaredSetting =
                $crate::__private::DeclaredSetting {
                    name: $name,
                    about: &[$($crate::__whispercms_about!($($attribute)*)),*],
                    of: "group",
                    options: $crate::__whispercms_setting_options!([] $($options)*),
                    fields: &[$($crate::__private::DeclaredSetting {
                        name: $crate::__private::value_name(stringify!($field)),
                        about: &[$($crate::__whispercms_about!($($of_field)*)),*],
                        of: stringify!($of),
                        options: $crate::__whispercms_setting_options!([] $($($rules)*)?),
                        fields: &[],
                    }),*],
                };
        }
    };
}

/// The type of a setting of a type, which is a list or not, and always has a value or not, by its options.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_setting_value {
    ($of:tt $list:tt [default] required: true $(, $($rest:tt)*)?) => {
        ::core::compile_error!("a setting that is `required` has no `default`")
    };
    ($of:tt $list:tt [required] default: $($rest:tt)*) => {
        ::core::compile_error!("a setting that is `required` has no `default`")
    };
    ($of:tt $list:tt [$($always:ident)?] required: true $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_value!($of $list [required] $($($rest)*)?)
    };
    ($of:tt $list:tt [$($always:ident)?] default: $value:literal $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_value!($of $list [default] $($($rest)*)?)
    };
    ($of:tt $list:tt [$($always:ident)?] default: $value:tt $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_value!($of $list [default] $($($rest)*)?)
    };
    ($of:tt $list:tt $always:tt list: true $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_value!($of [list] $always $($($rest)*)?)
    };
    ($of:tt $list:tt $always:tt $option:ident: $value:literal $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_value!($of $list $always $($($rest)*)?)
    };
    ($of:tt $list:tt $always:tt $option:ident: $value:tt $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_value!($of $list $always $($($rest)*)?)
    };
    ([$of:ty] [] []) => {
        ::core::option::Option<$of>
    };
    ([$of:ty] [list] []) => {
        ::core::option::Option<::std::vec::Vec<$of>>
    };
    ([$of:ty] [] [$always:ident]) => {
        $of
    };
    ([$of:ty] [list] [$always:ident]) => {
        ::std::vec::Vec<$of>
    };
}

/// The options of a setting, each with its value as it is written.
#[doc(hidden)]
#[macro_export]
macro_rules! __whispercms_setting_options {
    ([$($done:tt)*] $option:ident: $value:literal $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_options!(
            [$($done)* (stringify!($option), stringify!($value)),] $($($rest)*)?
        )
    };
    ([$($done:tt)*] $option:ident: $value:tt $(, $($rest:tt)*)?) => {
        $crate::__whispercms_setting_options!(
            [$($done)* (stringify!($option), stringify!($value)),] $($($rest)*)?
        )
    };
    ([$($done:tt)*]) => {
        &[$($done)*]
    };
}

/// The Rust type of each type of setting, by its name in a manifest.
#[doc(hidden)]
#[expect(non_camel_case_types, reason = "these are the names of a manifest")]
pub mod types {
    pub type text = String;
    pub type long_text = String;
    pub type integer = i64;
    pub type decimal = f64;
    pub type boolean = bool;
    pub type date = String;
    pub type choice = String;
    pub type color = String;
    pub type address = String;
    pub type media = String;
}

/// A type that a setting, a value in its list, or a field of its group can have. Only the SDK and
/// [`setting!`](crate::setting) implement it.
pub trait SettingValue: Sized {
    /// Reads it from what the host gave; `None` if it is something else.
    #[doc(hidden)]
    fn read(value: Option<&Value>) -> Option<Self>;

    /// What the host gives for it; `None` for one that is missing.
    #[doc(hidden)]
    fn write(&self) -> Option<Value>;
}

macro_rules! values {
    ($($of:ty),*) => {
        $(
            impl SettingValue for $of {
                fn read(value: Option<&Value>) -> Option<Self> {
                    serde_json::from_value(value?.clone()).ok()
                }

                fn write(&self) -> Option<Value> {
                    Some(Value::from(self.clone()))
                }
            }
        )*
    };
}

values!(String, i64, f64, bool);

impl<T: SettingValue> SettingValue for Vec<T> {
    fn read(value: Option<&Value>) -> Option<Self> {
        let items = value?.as_array()?.iter();
        items.map(|item| T::read(Some(item))).collect()
    }

    fn write(&self) -> Option<Value> {
        Some(self.iter().filter_map(T::write).collect())
    }
}

impl<T: SettingValue> SettingValue for Option<T> {
    fn read(value: Option<&Value>) -> Option<Self> {
        value.map_or(Some(None), |value| T::read(Some(value)).map(Some))
    }

    fn write(&self) -> Option<Value> {
        self.as_ref().and_then(T::write)
    }
}

/// The JSON object of `fields`, without those that have no value.
#[doc(hidden)]
#[must_use]
pub fn object(fields: &[(&'static str, Option<Value>)]) -> Value {
    let there = fields
        .iter()
        .filter_map(|(name, value)| Some(((*name).to_owned(), value.clone()?)));
    Value::Object(there.collect())
}

/// A setting that an extension declares. Only [`setting!`](crate::setting) makes types for them.
pub trait Setting {
    /// What reading it gives.
    type Value: SettingValue;

    /// Its name, as a site's files have it.
    const NAME: &'static str;

    /// What the manifest says of it.
    #[doc(hidden)]
    const DECLARED: DeclaredSetting;
}

/// What names a setting where it is read: its type, or for a group the constant called like its struct.
pub trait SettingKey {
    /// The setting.
    type Setting: Setting;
}

/// Names the group whose entries are `T`: `Rate` in `host.setting(&Rate)`.
#[derive(Clone, Copy, Debug)]
pub struct Entries<T>(PhantomData<T>);

impl<T> Entries<T> {
    /// The only one there is.
    #[doc(hidden)]
    pub const NEW: Self = Self(PhantomData);
}

impl<T: Setting> SettingKey for Entries<T> {
    type Setting = T;
}

/// A setting that this extension can read: one that `plugin!` or `theme!` lists in `settings`, which alone
/// implements this.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a setting that this extension lists",
    label = "list it in `whispercms::plugin!` or `whispercms::theme!`: `settings: [{Self}]`"
)]
pub trait Listed: Setting {}

/// What a manifest says of a setting, or of a field of a group.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct DeclaredSetting {
    /// Its name.
    pub name: &'static str,
    /// The lines of the comment above it, and `None` for each other attribute.
    pub about: &'static [Option<&'static str>],
    /// Its type, as a manifest has it.
    pub of: &'static str,
    /// Its other options, each with its value as it is written.
    pub options: &'static [(&'static str, &'static str)],
    /// The fields of a group.
    pub fields: &'static [DeclaredSetting],
}

impl DeclaredSetting {
    /// The default, with those of the fields of its entries.
    #[cfg(not(target_arch = "wasm32"))]
    fn default(&self) -> Option<Value> {
        let written = self.options.iter().find(|(name, _)| *name == "default")?.1;
        let mut value: Value = serde_json::from_str(written).ok()?;
        for entry in value.as_array_mut().into_iter().flatten() {
            if let Value::Object(entry) = entry {
                for field in self.fields {
                    if let Some(default) = field.default() {
                        entry.entry(field.name).or_insert(default);
                    }
                }
            }
        }
        Some(value)
    }
}

/// The value of `S` when a site gives none.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unset<S: Setting>() -> Result<S::Value, SettingError> {
    S::Value::read(S::DECLARED.default().as_ref()).ok_or(SettingError::Unreadable)
}

/// Why a setting was not read.
///
/// ```
/// use whispercms::SettingError;
///
/// assert_eq!(SettingError::Denied.to_string(), "the site does not grant `read-settings`");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingError {
    /// The site does not grant the capability `read-settings`.
    Denied,
    /// The host has no such setting, or gives something that is not of its type: the package was not made by
    /// `whisper extension build` from this module.
    Unreadable,
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Denied => "the site does not grant `read-settings`",
            Self::Unreadable => "the host does not know this setting as it is declared",
        })
    }
}

impl std::error::Error for SettingError {}

/// The room for a value that is read at once; a longer one is read a second time.
const ROOM: usize = 256;

/// The value of `S`, which `read` copies.
/// What the host says when the site does not grant `read-settings`.
const DENIED: i32 = -2;

/// What the host says of a setting without a value.
const NONE: i32 = -3;

pub(crate) fn read<S: Setting>(
    read: impl Fn(&str, &mut [u8]) -> i32,
) -> Result<S::Value, SettingError> {
    let mut data = vec![0; ROOM];
    let length = read(S::NAME, &mut data);
    let value = match usize::try_from(length) {
        Ok(length) => {
            if length > data.len() {
                data.resize(length, 0);
                // The same setting has the same value.
                let _: i32 = read(S::NAME, &mut data);
            }
            data.truncate(length);
            let value = serde_json::from_slice(&data);
            Some(value.map_err(|_| SettingError::Unreadable)?)
        }
        Err(_) if length == DENIED => return Err(SettingError::Denied),
        Err(_) if length == NONE => None,
        Err(_) => return Err(SettingError::Unreadable),
    };
    S::Value::read(value.as_ref()).ok_or(SettingError::Unreadable)
}

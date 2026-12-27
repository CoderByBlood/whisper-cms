//! What a handler may ask the host for (contracts/host-interface.md *A lookup*).

use serde_json::{Map, Value as Json};

use super::SitePath;
use crate::address::{ArchiveDate, PageNumber};
use crate::content::{ContentKind, FieldName, TaxonomySlug, TypeSlug};
use crate::policy::IdentityName;
use crate::search::Typed;
use crate::template::Decimal;

/// The most that the lookups of one call may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookupLimits;

impl LookupLimits {
    /// The lookups of a call.
    pub const LOOKUPS: usize = 20;
    /// The lookups of a call that is asked about entries of the sitemap, each of which may need some.
    pub const LOOKUPS_OF_FILTERS: usize = 100;
    /// The items of one.
    pub const ITEMS: u8 = 100;
    /// The items of one that gives their bodies or texts.
    pub const BODIES: u8 = 20;
    /// The bytes of the bodies and texts of a call together.
    pub const BODY_BYTES: usize = 8 << 20;
    /// The bytes of the text of an item.
    pub const TEXT: usize = 64 << 10;
    /// The bytes of a lookup, as it is written.
    pub const BYTES: usize = 16 << 10;
    /// The conditions on fields of one lookup.
    pub const CONDITIONS: usize = 8;
}

/// Why a lookup is refused, which ends the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum LookupProblem {
    /// It is not an object of JSON, or longer than [`LookupLimits::BYTES`].
    #[error("a lookup must be an object of JSON of at most 16 KiB")]
    NotJson,
    /// It has a field that lookups do not have, or asks for several things.
    #[error(
        "a lookup must have only one of `shown`, `item`, `items`, `around`, `listings`, and `menu`, and no \
         field that lookups do not have"
    )]
    UnknownField,
    /// It asks for items of every kind without words to search for.
    #[error("a lookup without `shown`, `item`, and `items` must have `words`")]
    NoWords,
    /// It asks for items by more than one thing.
    #[error(
        "a lookup may have only one of `term`, `author`, `date`, `below`, and `fields` with `order`"
    )]
    Combined,
    /// One of its fields is not what it has to be.
    #[error("`{field}` of a lookup must be {expected}")]
    Field {
        /// The field.
        field: &'static str,
        /// What it has to be.
        expected: &'static str,
    },
}

impl LookupProblem {
    /// It asks for what is below an item of a kind that has none below others, or by its words.
    pub const BELOW: Self = Self::Field {
        field: "below",
        expected: "without `words`, and for a type whose items can be below others",
    };

    /// A plugin asks for HTML in `field`.
    const fn html(field: &'static str) -> Self {
        Self::Field {
            field,
            expected: "left out in a plugin, which gets `text`",
        }
    }
}

/// A question for published content.
#[derive(Clone, Debug, PartialEq)]
pub enum Lookup {
    /// The item that the page shows, or in a filter of the sitemap that of an entry.
    Shown {
        /// The number of the entry, from 0.
        entry: Option<usize>,
        /// What is wanted of its content.
        content: Contents,
    },
    /// The item at an address.
    Item {
        /// The address on the site's host, as the host gives them.
        address: SitePath,
        /// What is wanted of its content.
        content: Contents,
    },
    /// Items of a kind, or with some words.
    Items(LookupItems),
    /// The items of its kind just before and after the one at an address.
    Around(SitePath),
    /// The listings that visitors see: that of the posts, and those of the declared types.
    Listings,
    /// What the location of this name shows, if the theme declares it.
    Menu(String),
}

/// What of the content of items is wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Contents {
    /// Whether their bodies are.
    pub body: bool,
    /// Whether their texts without markup are.
    pub text: bool,
}

/// A question for a page of items.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupItems {
    /// Their kind; `None`, only with words, for every kind that the site's search finds.
    pub kind: Option<ContentKind>,
    /// The words that they have, read as on the search page.
    pub words: Option<Typed>,
    /// Whether the newest of those with the words come first, and not the best matches.
    pub by_date: bool,
    /// Which of them.
    pub selection: Selection,
    /// Which page.
    pub page: PageNumber,
    /// How many are on a page, never more than a lookup may give; `None` for as many as the site's
    /// listings have, or fewer.
    pub per_page: Option<u8>,
    /// What is wanted of their contents.
    pub contents: Contents,
}

impl LookupItems {
    /// How many items a page has on a site whose listings have `site`.
    #[must_use]
    pub fn size(&self, site: u8) -> u8 {
        let most = if self.contents.body || self.contents.text {
            LookupLimits::BODIES
        } else {
            LookupLimits::ITEMS
        };
        self.per_page.unwrap_or(site).min(most)
    }
}

/// Which items of a kind are asked for: one thing, as the content index can answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Selection {
    /// All of them, as in the kind's listing.
    All,
    /// Those that hold a term, or one below it.
    Term {
        /// The taxonomy.
        taxonomy: TaxonomySlug,
        /// The term: its whole path, or the last slug of only one.
        term: String,
    },
    /// Those of an author.
    Author(IdentityName),
    /// Those dated in a period.
    Date(ArchiveDate),
    /// Those directly below the item at an address, or at the top for the home address. Only for a kind
    /// whose items can be below others.
    Below(SitePath),
    /// Those whose fields meet every condition, sorted by a field if one is given.
    Fields {
        /// The conditions.
        conditions: Vec<LookupCondition>,
        /// The field, and whether the least comes first.
        order: Option<(FieldName, bool)>,
    },
}

/// A condition on a custom field.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupCondition {
    /// The field.
    pub field: FieldName,
    /// How it is compared.
    pub test: LookupTest,
    /// With what.
    pub value: LookupValue,
}

/// How a field is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LookupTest {
    /// Equal, written `=`.
    Equal,
    /// At least, written `>=`.
    AtLeast,
    /// At most, written `<=`.
    AtMost,
    /// A list that has it, written `contains`.
    Contains,
}

/// A value that a field is compared with. Which one a field can have, its declaration says.
#[derive(Clone, Debug, PartialEq)]
pub enum LookupValue {
    /// Text, a date, a choice, or an address.
    Text(String),
    /// A whole number.
    Integer(i64),
    /// A number.
    Decimal(Decimal),
    /// True or false.
    Bool(bool),
}

/// What `items` can be, for problems.
const KIND: &str = "`post`, `page`, or a declared type";

impl Lookup {
    /// Reads the lookup that a module asks, of which nothing is to be trusted.
    ///
    /// ```
    /// use domain::theme::{Lookup, LookupProblem};
    ///
    /// assert!(Lookup::parse(br#"{"items":"post","term":"tags:boats","page":2}"#).is_ok());
    /// assert_eq!(
    ///     Lookup::parse(br#"{"items":"post","term":"tags:boats","author":"ana"}"#),
    ///     Err(LookupProblem::Combined)
    /// );
    /// ```
    ///
    /// # Errors
    ///
    /// The first [`LookupProblem`].
    pub fn parse(bytes: &[u8]) -> Result<Self, LookupProblem> {
        if bytes.len() > LookupLimits::BYTES {
            return Err(LookupProblem::NotJson);
        }
        let Ok(Json::Object(mut fields)) = serde_json::from_slice(bytes) else {
            return Err(LookupProblem::NotJson);
        };
        if let Some(menu) = fields.remove("menu") {
            let expected = "the name of a location";
            return match menu {
                Json::String(name) if fields.is_empty() => Ok(Self::Menu(name)),
                Json::String(_) => Err(LookupProblem::UnknownField),
                _ => Err(LookupProblem::Field {
                    field: "menu",
                    expected,
                }),
            };
        }
        let [shown, item, around, listings] =
            ["shown", "item", "around", "listings"].map(|name| fields.remove(name));
        let lookup = match (shown, item, around, listings) {
            (Some(shown), None, None, None) => Self::Shown {
                entry: entry(shown)?,
                content: contents(&mut fields, "body")?,
            },
            (None, Some(item), None, None) => Self::Item {
                address: address(&item, "item")?,
                content: contents(&mut fields, "body")?,
            },
            (None, None, Some(around), None) => Self::Around(address(&around, "around")?),
            (None, None, None, Some(Json::Bool(true))) => Self::Listings,
            (None, None, None, Some(_)) => {
                return Err(LookupProblem::Field {
                    field: "listings",
                    expected: "true",
                });
            }
            (None, None, None, None) => {
                let kind = fields.remove("items");
                Self::Items(items(kind.as_ref(), &mut fields)?)
            }
            _ => return Err(LookupProblem::UnknownField),
        };
        if fields.is_empty() {
            Ok(lookup)
        } else {
            Err(LookupProblem::UnknownField)
        }
    }

    /// Why a plugin cannot ask this, if it cannot: it gets texts, and no HTML
    /// (specs/038-sitemaps-discovery research R6).
    ///
    /// ```
    /// use domain::theme::Lookup;
    ///
    /// let asks = |json: &str| Lookup::parse(json.as_bytes()).map(|asked| asked.problem_of_plugins().is_none());
    /// assert_eq!(asks(r#"{"item":"/a/","text":true}"#), Ok(true));
    /// assert_eq!(asks(r#"{"item":"/a/","body":true}"#), Ok(false));
    /// ```
    #[must_use]
    pub const fn problem_of_plugins(&self) -> Option<LookupProblem> {
        match self {
            Self::Shown { content, .. } | Self::Item { content, .. } if content.body => {
                Some(LookupProblem::html("body"))
            }
            Self::Items(items) if items.contents.body => Some(LookupProblem::html("bodies")),
            _ => None,
        }
    }
}

/// The entry that `shown` names, if it names one.
fn entry(shown: Json) -> Result<Option<usize>, LookupProblem> {
    let problem = LookupProblem::Field {
        field: "shown",
        expected: "an object with nothing, or with `entry`, the number of an entry from 0",
    };
    let Json::Object(mut shown) = shown else {
        return Err(problem);
    };
    let entry = shown.remove("entry");
    let number = entry.map(|entry| { entry.as_u64() }.and_then(|one| usize::try_from(one).ok()));
    match number {
        Some(None) => Err(problem),
        _ if !shown.is_empty() => Err(problem),
        number => Ok(number.flatten()),
    }
}

/// What of contents is wanted, where the field `body` asks for bodies.
fn contents(fields: &mut Map<String, Json>, body: &'static str) -> Result<Contents, LookupProblem> {
    flag(fields, body).and_then(|body| flag(fields, "text").map(|text| Contents { body, text }))
}

/// What an address in a lookup has to be.
const ADDRESS: &str = "an address on the site that begins with `/`";

/// The address `json`, which the field `field` has.
fn address(json: &Json, field: &'static str) -> Result<SitePath, LookupProblem> {
    let expected = ADDRESS;
    { json.as_str().and_then(SitePath::new) }.ok_or(LookupProblem::Field { field, expected })
}

/// The field `name` of `fields` if it is there and not null, as `read` reads it.
fn take<T>(
    fields: &mut Map<String, Json>,
    field: &'static str,
    expected: &'static str,
    read: impl FnOnce(&Json) -> Option<T>,
) -> Result<Option<T>, LookupProblem> {
    fields
        .remove(field)
        .filter(|json| !json.is_null())
        .map(|json| read(&json).ok_or(LookupProblem::Field { field, expected }))
        .transpose()
}

fn flag(fields: &mut Map<String, Json>, field: &'static str) -> Result<bool, LookupProblem> {
    take(fields, field, "true or false", Json::as_bool).map(Option::unwrap_or_default)
}

/// Reads a question for items of `kind`, with the other `fields`.
fn items(
    kind: Option<&Json>,
    fields: &mut Map<String, Json>,
) -> Result<LookupItems, LookupProblem> {
    let words = take(fields, "words", "text", |json| {
        json.as_str().map(Typed::new)
    })?;
    let expected = LookupProblem::Field {
        field: "items",
        expected: KIND,
    };
    let kind = match kind.filter(|kind| !kind.is_null()) {
        Some(kind) => Some(kind.as_str().and_then(kind_of).ok_or(expected)?),
        None if words.is_none() => return Err(LookupProblem::NoWords),
        // Only a type has fields.
        None if fields.contains_key("fields") => return Err(expected),
        None => None,
    };
    let by_date = if words.is_some() {
        take(
            fields,
            "order",
            "`match` or `date` in a lookup with `words`",
            |json| match json.as_str()? {
                "match" => Some(false),
                "date" => Some(true),
                _ => None,
            },
        )?
    } else {
        None
    };
    let selection = selection(fields)?;
    let has_none = words.is_some() || kind.is_none_or(|kind| kind == ContentKind::Post);
    if has_none && matches!(selection, Selection::Below(_)) {
        return Err(LookupProblem::BELOW);
    }
    Ok(LookupItems {
        kind,
        words,
        by_date: by_date.unwrap_or_default(),
        selection,
        page: take(fields, "page", "1 to 999999", |json| {
            PageNumber::parse(&json.as_u64()?.to_string())
        })?
        .unwrap_or(PageNumber::FIRST),
        per_page: take(fields, "per_page", "1 or more", |json| {
            let number = json.as_u64().filter(|number| *number > 0)?;
            Some(u8::try_from(number).unwrap_or(u8::MAX))
        })?,
        contents: contents(fields, "bodies")?,
    })
}

/// The kind that lookups call `name`.
fn kind_of(name: &str) -> Option<ContentKind> {
    match name {
        "post" => Some(ContentKind::Post),
        "page" => Some(ContentKind::Page),
        slug => TypeSlug::new(slug).ok().map(ContentKind::Custom),
    }
}

/// Reads which items are asked for.
fn selection(fields: &mut Map<String, Json>) -> Result<Selection, LookupProblem> {
    let term = take(
        fields,
        "term",
        "a taxonomy, `:`, and a term, such as `categories:guides`",
        |json| {
            let (taxonomy, term) = json.as_str()?.split_once(':')?;
            Some(Selection::Term {
                taxonomy: TaxonomySlug::new(taxonomy).ok()?,
                term: term.to_owned(),
            })
        },
    )?;
    let author = take(fields, "author", "the name of an author", |json| {
        let name = json.as_str()?;
        IdentityName::new(name).ok().map(Selection::Author)
    })?;
    let date = take(
        fields,
        "date",
        "a year, a month, or a day, such as `2026-12`",
        |json| period(json.as_str()?).map(Selection::Date),
    )?;
    let below = take(fields, "below", ADDRESS, |json| {
        json.as_str().and_then(SitePath::new).map(Selection::Below)
    })?;
    let conditions = take(
        fields,
        "fields",
        "at most 8 lists of a field, one of `=`, `>=`, `<=`, and `contains`, and a value",
        |json| {
            let conditions = json.as_array()?;
            (conditions.len() <= LookupLimits::CONDITIONS)
                .then(|| conditions.iter().map(condition).collect::<Option<Vec<_>>>())
                .flatten()
        },
    )?;
    let order = take(
        fields,
        "order",
        "a field, and `ascending` or `descending`",
        |json| match json.as_array()?.as_slice() {
            [field, direction] => {
                let field = FieldName::new(field.as_str()?).ok()?;
                match direction.as_str()? {
                    "ascending" => Some((field, true)),
                    "descending" => Some((field, false)),
                    _ => None,
                }
            }
            _ => None,
        },
    )?;
    let by_fields = (conditions.is_some() || order.is_some()).then(|| Selection::Fields {
        conditions: conditions.unwrap_or_default(),
        order,
    });
    let mut selections = [term, author, date, below, by_fields].into_iter().flatten();
    let selection = selections.next().unwrap_or(Selection::All);
    if selections.next().is_some() {
        Err(LookupProblem::Combined)
    } else {
        Ok(selection)
    }
}

/// Reads a year, a month, or a day, such as `2026`, `2026-12`, or `2026-12-21`.
fn period(text: &str) -> Option<ArchiveDate> {
    let digits = |text: &str, length| {
        (text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit())).then(|| {
            text.bytes()
                .fold(0, |number, digit| number * 10 + i16::from(digit - b'0'))
        })
    };
    let small = |text: &str| digits(text, 2).and_then(|number| i8::try_from(number).ok());
    let parts: Vec<&str> = text.split('-').collect();
    let (year, month, day) = match parts.as_slice() {
        [year] => (digits(year, 4)?, None, None),
        [year, month] => (digits(year, 4)?, Some(small(month)?), None),
        [year, month, day] => (digits(year, 4)?, Some(small(month)?), Some(small(day)?)),
        _ => return None,
    };
    ArchiveDate::new(year, month, day).ok()
}

/// Reads a condition on a field.
fn condition(json: &Json) -> Option<LookupCondition> {
    let [field, test, value] = json.as_array()?.as_slice() else {
        return None;
    };
    let field = FieldName::new(field.as_str()?).ok()?;
    let test = match test.as_str()? {
        "=" => LookupTest::Equal,
        ">=" => LookupTest::AtLeast,
        "<=" => LookupTest::AtMost,
        "contains" => LookupTest::Contains,
        _ => return None,
    };
    let value = match value {
        Json::String(string) => Some(LookupValue::Text(string.clone())),
        Json::Bool(truth) => Some(LookupValue::Bool(*truth)),
        Json::Number(number) => number.as_i64().map(LookupValue::Integer).or_else(|| {
            // A number of JSON is finite.
            let number = Decimal::new(number.as_f64().unwrap_or_default());
            number.ok().map(LookupValue::Decimal)
        }),
        Json::Null | Json::Array(_) | Json::Object(_) => None,
    };
    value.map(|value| LookupCondition { field, test, value })
}

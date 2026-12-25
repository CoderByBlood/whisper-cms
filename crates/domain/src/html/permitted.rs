//! The elements and attributes content may hold: the built-in list, and what a site adds
//! (specs/016-content-rendering data-model.md `PermittedHtml`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{AddressUse, AttributeName, ElementName, names};
use crate::configuration::{Fingerprint, InvalidValue};

/// The most elements a site may add, and the most attributes it may add to each, or to all.
pub const MAX_ADDITIONS: usize = 100;

/// The attributes every permitted element may have.
const EVERYWHERE: [&str; 4] = ["dir", "id", "lang", "title"];

/// The built-in elements, each with its own attributes.
const BUILT_IN: &[(&str, &[&str])] = &[
    (
        "a",
        &[
            "aria-label",
            "data-footnote-backref",
            "data-footnote-backref-idx",
            "data-footnote-ref",
            "href",
        ],
    ),
    ("abbr", &[]),
    ("b", &[]),
    ("bdi", &[]),
    ("bdo", &[]),
    ("blockquote", &["cite"]),
    ("br", &[]),
    ("caption", &[]),
    ("cite", &[]),
    ("code", &[]),
    ("col", &["span"]),
    ("colgroup", &["span"]),
    ("dd", &[]),
    ("del", &["cite", "datetime"]),
    ("details", &["open"]),
    ("dfn", &[]),
    ("div", &[]),
    ("dl", &[]),
    ("dt", &[]),
    ("em", &[]),
    ("figcaption", &[]),
    ("figure", &[]),
    ("h1", &[]),
    ("h2", &[]),
    ("h3", &[]),
    ("h4", &[]),
    ("h5", &[]),
    ("h6", &[]),
    ("hr", &[]),
    ("i", &[]),
    ("img", &["alt", "height", "sizes", "src", "srcset", "width"]),
    ("input", &["checked", "disabled"]),
    ("ins", &["cite", "datetime"]),
    ("kbd", &[]),
    ("li", &["value"]),
    ("mark", &[]),
    ("ol", &["reversed", "start", "type"]),
    ("p", &[]),
    ("pre", &[]),
    ("q", &["cite"]),
    ("rp", &[]),
    ("rt", &[]),
    ("ruby", &[]),
    ("s", &[]),
    ("samp", &[]),
    ("section", &["data-footnotes"]),
    ("small", &[]),
    ("span", &[]),
    ("strong", &[]),
    ("sub", &[]),
    ("summary", &[]),
    ("sup", &[]),
    ("table", &[]),
    ("tbody", &[]),
    ("td", &["align", "colspan", "rowspan"]),
    ("tfoot", &[]),
    ("th", &["align", "colspan", "rowspan", "scope"]),
    ("thead", &[]),
    ("time", &["datetime"]),
    ("tr", &[]),
    ("u", &[]),
    ("ul", &[]),
    ("var", &[]),
    ("wbr", &[]),
];

/// The built-in attributes that may have certain values only: of an element, an attribute, and
/// how its value starts, or the whole value.
const WITH_VALUE: &[(&str, &str, Value)] = &[
    ("a", "class", Value::Is("footnote-backref")),
    ("code", "class", Value::Language),
    ("input", "type", Value::Is("checkbox")),
    ("section", "class", Value::Is("footnotes")),
    ("sup", "class", Value::Is("footnote-ref")),
];

/// The properties a permitted inline style may set: those of text, colour, and box size, in
/// order. None of them loads anything or moves an element over others.
const STYLE_PROPERTIES: &[&str] = &[
    "background-color",
    "color",
    "direction",
    "font-family",
    "font-size",
    "font-style",
    "font-variant",
    "font-weight",
    "height",
    "letter-spacing",
    "line-height",
    "list-style-type",
    "max-height",
    "max-width",
    "min-height",
    "min-width",
    "text-align",
    "text-decoration",
    "text-indent",
    "text-transform",
    "vertical-align",
    "white-space",
    "width",
    "word-break",
    "word-spacing",
];

/// What a built-in attribute's value may be.
#[derive(Clone, Copy)]
enum Value {
    /// This.
    Is(&'static str),
    /// A code block's language, as `language-…`.
    Language,
}

impl Value {
    /// Whether `value` is allowed.
    fn allows(self, value: &str) -> bool {
        match self {
            Self::Is(only) => value == only,
            Self::Language => {
                value.starts_with("language-") && !value.contains(char::is_whitespace)
            }
        }
    }
}

/// The HTML that content may hold: the built-in list, with what the site adds to it. Whatever a
/// site adds, nothing in it can run script in the page or change the page as a whole. Clones share it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PermittedHtml {
    elements: Arc<BTreeMap<String, BTreeSet<String>>>,
    everywhere: Arc<BTreeSet<String>>,
    added_elements: Arc<BTreeMap<ElementName, BTreeSet<AttributeName>>>,
    added_everywhere: Arc<BTreeSet<AttributeName>>,
}

impl Default for PermittedHtml {
    fn default() -> Self {
        Self::built_in()
    }
}

impl PermittedHtml {
    /// The built-in list: text structure, tables, quotes, lists, figures, images, details,
    /// abbreviations, and code (FR-003).
    ///
    /// ```
    /// # use domain::html::PermittedHtml;
    /// let permitted = PermittedHtml::built_in();
    /// assert!(permitted.permits("details"));
    /// assert!(!permitted.permits("iframe"));
    /// ```
    #[must_use]
    pub fn built_in() -> Self {
        let elements = BUILT_IN
            .iter()
            .map(|(name, own)| ((*name).to_owned(), owned(own)));
        Self {
            elements: Arc::new(elements.collect()),
            everywhere: Arc::new(owned(&EVERYWHERE)),
            added_elements: Arc::default(),
            added_everywhere: Arc::default(),
        }
    }

    /// This list with `everywhere`, attributes that every permitted element may have, and
    /// `elements`, each a new element with its attributes, or more attributes for one already
    /// permitted.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadHtml`] for more than [`MAX_ADDITIONS`] elements, or attributes of one
    /// element or of all.
    pub fn with(
        self,
        everywhere: BTreeSet<AttributeName>,
        elements: BTreeMap<ElementName, BTreeSet<AttributeName>>,
    ) -> Result<Self, InvalidValue> {
        let most = elements
            .values()
            .map(BTreeSet::len)
            .chain([elements.len(), everywhere.len()])
            .max()
            .unwrap_or_default();
        if most > MAX_ADDITIONS {
            return Err(InvalidValue::BadHtml {
                reason: "must permit at most 100 elements, and at most 100 attributes for each"
                    .to_owned(),
            });
        }
        let mut all = Arc::unwrap_or_clone(self.elements);
        let mut attributes = Arc::unwrap_or_clone(self.everywhere);
        attributes.extend(everywhere.iter().map(|name| name.as_str().to_owned()));
        for (name, more) in &elements {
            all.entry(name.as_str().to_owned())
                .or_default()
                .extend(more.iter().map(|attribute| attribute.as_str().to_owned()));
        }
        Ok(Self {
            elements: Arc::new(all),
            everywhere: Arc::new(attributes),
            added_elements: Arc::new(elements),
            added_everywhere: Arc::new(everywhere),
        })
    }

    /// Whether the element named `element`, in lowercase, is permitted.
    #[must_use]
    pub fn permits(&self, element: &str) -> bool {
        self.elements.contains_key(element)
    }

    /// Whether `element` may have `attribute` with `value`. What an address may lead to is a
    /// question of its own: see [`AddressUse::accepts`].
    #[must_use]
    pub fn permits_attribute(&self, element: &str, attribute: &str, value: &str) -> bool {
        let Some(own) = self.elements.get(element) else {
            return false;
        };
        let named = own.contains(attribute) || self.everywhere.contains(attribute);
        let value_allowed = match attribute {
            "id" => !value.is_empty() && !value.contains(char::is_whitespace),
            // None of the properties a style may set takes an address, and an escape could hide one.
            "style" => !value.to_ascii_lowercase().contains("url") && !value.contains('\\'),
            _ => true,
        };
        (named && value_allowed)
            || WITH_VALUE
                .iter()
                .any(|(of, name, rule)| *of == element && *name == attribute && rule.allows(value))
    }

    /// Whether a permitted `style` attribute may set `property`, in lowercase.
    #[must_use]
    pub fn permits_style(property: &str) -> bool {
        STYLE_PROPERTIES.contains(&property)
    }

    /// The properties a permitted `style` attribute may set.
    pub fn style_properties() -> impl Iterator<Item = &'static str> {
        STYLE_PROPERTIES.iter().copied()
    }

    /// What the address in the attribute `name` is for, on any element; `None` when it holds
    /// none.
    #[must_use]
    pub fn address_use(name: &str) -> Option<AddressUse> {
        names::address_use(name)
    }

    /// The permitted elements, in order.
    pub fn elements(&self) -> impl Iterator<Item = &str> {
        self.elements.keys().map(String::as_str)
    }

    /// The attributes that every permitted element may have, for some value at least.
    pub fn attributes_everywhere(&self) -> impl Iterator<Item = &str> {
        self.everywhere.iter().map(String::as_str)
    }

    /// The attributes `element` may have besides [those of every element](Self::attributes_everywhere), for
    /// some value at least.
    pub fn attributes<'a>(&'a self, element: &'a str) -> impl Iterator<Item = &'a str> {
        let own = self.elements.get(element).into_iter().flatten();
        own.map(String::as_str).chain(
            WITH_VALUE
                .iter()
                .filter(move |(of, _, _)| *of == element)
                .map(|(_, name, _)| *name),
        )
    }

    /// The digest of what the site adds to the built-in list: rendered content is right only for the
    /// list it was made with (specs/030-site-search research R17).
    ///
    /// ```
    /// # use std::collections::{BTreeMap, BTreeSet};
    /// # use domain::html::{AttributeName, PermittedHtml};
    /// let built_in = PermittedHtml::built_in();
    /// let more = BTreeSet::from([AttributeName::parse("data-id").unwrap()]);
    /// let with_more = built_in.clone().with(more, BTreeMap::new()).unwrap();
    /// assert_ne!(built_in.digest(), with_more.digest());
    /// ```
    #[must_use]
    pub fn digest(&self) -> Fingerprint {
        Fingerprint::of_lines(b"whispercms-html\n", self.additions().into_iter())
    }

    /// What the site added, as settings and their values in a fixed order, for its fingerprint.
    #[must_use]
    pub fn additions(&self) -> Vec<(String, String)> {
        let listed = |names: &BTreeSet<AttributeName>| {
            let names: Vec<&str> = names.iter().map(AttributeName::as_str).collect();
            names.join(" ")
        };
        let everywhere = (!self.added_everywhere.is_empty())
            .then(|| ("html.attributes".to_owned(), listed(&self.added_everywhere)));
        everywhere
            .into_iter()
            .chain(
                self.added_elements
                    .iter()
                    .map(|(name, own)| (format!("html.elements.{}", name.as_str()), listed(own))),
            )
            .collect()
    }
}

/// `names`, owned.
fn owned(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

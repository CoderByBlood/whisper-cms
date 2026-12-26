//! What a plugin adds to a menu of the theme (docs/guide/extensions.md, *Entries of menus*).

use serde_json::{Map, Value, json};

use crate::proposal::{Proposal, Propose, sealed};

/// An entry of a menu, with those below it. It has a label, and it leads somewhere or has entries below it, or
/// both. The entries that a plugin adds to one page are 20 at most, those below others included, on five levels
/// at most.
///
/// ```
/// use whispercms::{Host, MenuItem, Recorder};
///
/// let boats = MenuItem::new("Boats", "/shop/boats/");
/// let shop = MenuItem::new("Shop", "/shop/").below(boats);
/// assert_eq!(Recorder::new().propose(shop.at_end("primary")), Ok(()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MenuItem {
    label: String,
    address: Option<String>,
    below: Vec<Self>,
}

impl MenuItem {
    /// The entry `label` that leads to `address`: a path on the site, such as `/shop/`, or an `https:`,
    /// `http:`, `mailto:`, or `tel:` address.
    #[must_use]
    pub fn new(label: &str, address: &str) -> Self {
        Self {
            address: Some(address.to_owned()),
            ..Self::heading(label)
        }
    }

    /// The entry `label` that leads nowhere. It needs entries below it.
    #[must_use]
    pub fn heading(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            address: None,
            below: Vec::new(),
        }
    }

    /// The same entry, with `item` as the last of those below it.
    #[must_use]
    pub fn below(mut self, item: Self) -> Self {
        self.below.push(item);
        self
    }

    /// This entry before those of the owner, at the location of the theme that is called `location`.
    #[must_use]
    pub fn at_start(self, location: &str) -> MenuInsert {
        self.at(location, "start")
    }

    /// This entry after those of the owner, at the location of the theme that is called `location`.
    #[must_use]
    pub fn at_end(self, location: &str) -> MenuInsert {
        self.at(location, "end")
    }

    fn at(self, location: &str, end: &'static str) -> MenuInsert {
        MenuInsert {
            location: location.to_owned(),
            end,
            entry: self,
            kinds: Vec::new(),
            path: None,
        }
    }

    fn json(self) -> Value {
        let mut fields = Map::new();
        fields.insert("label".to_owned(), Value::String(self.label));
        if let Some(address) = self.address {
            fields.insert("address".to_owned(), Value::String(address));
        }
        if !self.below.is_empty() {
            let below = self.below.into_iter().map(Self::json).collect();
            fields.insert("below".to_owned(), below);
        }
        Value::Object(fields)
    }
}

/// A [`MenuItem`] at one end of a location, on every page unless it says otherwise. It is possible while handling
/// `request.received` and `content.resolved`.
///
/// ```
/// use whispercms::{Host, MenuItem, Recorder};
///
/// let cart = MenuItem::new("Cart", "/shop/cart/").at_end("primary");
/// let cart = cart.on_kind("page").below_path("/shop/");
/// assert_eq!(Recorder::new().propose(cart), Ok(()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MenuInsert {
    location: String,
    end: &'static str,
    entry: MenuItem,
    kinds: Vec<String>,
    path: Option<String>,
}

impl MenuInsert {
    /// Only on pages of `kind`, such as `home`; called again, also on those of that kind.
    #[must_use]
    pub fn on_kind(mut self, kind: &str) -> Self {
        self.kinds.push(kind.to_owned());
        self
    }

    /// Only on pages at `path`, such as `/shop/`, and below it.
    #[must_use]
    pub fn below_path(mut self, path: &str) -> Self {
        self.path = Some(path.to_owned());
        self
    }
}

impl sealed::Sealed for MenuInsert {}
impl Propose for MenuInsert {}

impl From<MenuInsert> for Proposal {
    fn from(insert: MenuInsert) -> Self {
        let mut fields = Map::new();
        fields.insert("menu".to_owned(), Value::String(insert.location));
        fields.insert("at".to_owned(), json!(insert.end));
        fields.insert("entry".to_owned(), insert.entry.json());
        Self::for_pages(fields, insert.kinds, insert.path, None)
    }
}

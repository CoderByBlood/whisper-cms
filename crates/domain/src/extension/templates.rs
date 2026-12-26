//! What a theme's manifest says about its templates (specs/032-default-theme
//! contracts/configuration.md).

use std::collections::BTreeMap;

use serde_json::Value as Json;

use super::ShownText;
use super::manifest::quoted;
use crate::configuration::InvalidValue;
use crate::menu::LocationName;
use crate::template::TemplateName;
use crate::theme::{Locations, Offer, OfferedFor, Offers};
use crate::widget::{OfferedWidgets, WidgetName};

/// What a theme says about its templates: `[templates]` of its manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Templates {
    /// Whether answers may leave the choice of the template to the host.
    pub hierarchy: bool,
    /// The templates that authors can choose for an item.
    pub offers: Offers,
    /// The places where menus can be shown.
    pub locations: Locations,
    /// The places where widgets can be shown (specs/035-theme-regions-widgets).
    pub regions: Locations,
}

impl Templates {
    /// Whether it says anything that came with host interface 0.3.9, which is everything but locations
    /// and regions.
    #[must_use]
    pub fn is_used(&self) -> bool {
        self.hierarchy || !self.offers.all().is_empty()
    }

    /// The tables of the manifest that say it, with `hierarchy` first; nothing if there is nothing to say.
    pub(super) fn to_toml(&self) -> String {
        let hierarchy = if self.hierarchy {
            "\n[templates]\nhierarchy = true\n"
        } else {
            ""
        };
        let offers = self.offers.all().iter().map(|(template, offer)| {
            let kinds: Vec<_> = offer
                .kinds()
                .map(|kind| quoted(&kind.to_string()))
                .collect();
            format!(
                "\n[templates.offers.{}]\nname = {}\nkinds = [{}]\n",
                quoted(template.as_str()),
                quoted(offer.name().as_str()),
                kinds.join(", ")
            )
        });
        let places = [("locations", &self.locations), ("regions", &self.regions)];
        let places = places.into_iter().flat_map(|(what, places)| {
            places.all().iter().map(move |(place, text)| {
                let text = quoted(text.as_str());
                format!("\n[templates.{what}.{place}]\ndescription = {text}\n")
            })
        });
        std::iter::once(hierarchy.to_owned())
            .chain(offers)
            .chain(places)
            .collect()
    }

    /// Reads the settings of a project.
    ///
    /// # Errors
    ///
    /// Each key that is wrong, and why.
    pub(super) fn read(json: &Json) -> Result<Self, Vec<(String, InvalidValue)>> {
        let mut read = Read::of("templates");
        let mut templates = Self::default();
        for (key, value) in read.table("", json) {
            match key.as_str() {
                "hierarchy" => {
                    let said = value.as_bool().ok_or(InvalidValue::Malformed {
                        reason: "must be `true` or `false`",
                    });
                    templates.hierarchy = read.take(&key, said).unwrap_or_default();
                }
                "offers" => {
                    let offers = read.table("offers", value);
                    let offers = offers.into_iter().filter_map(|(name, offer)| {
                        let place = format!("offers.{name}");
                        let name = read.take(&place, TemplateName::new(&name));
                        name.zip(read.offer(&place, offer))
                    });
                    let offers: BTreeMap<_, _> = offers.collect();
                    let offers = read.take(&key, Offers::new(offers));
                    templates.offers = offers.unwrap_or_default();
                }
                "locations" => templates.locations = read.places(&key, value),
                "regions" => templates.regions = read.places(&key, value),
                _ => read.unknown(key),
            }
        }
        if read.wrong.is_empty() {
            Ok(templates)
        } else {
            Err(read.wrong)
        }
    }
}

/// Reads the widgets that the settings of a project offer, each a table with its description.
///
/// # Errors
///
/// Each key that is wrong, and why.
pub(super) fn offered(json: &Json) -> Result<OfferedWidgets, Vec<(String, InvalidValue)>> {
    let mut read = Read::of("widgets");
    let widgets = read.described("", json, WidgetName::new);
    let widgets = read.take("", OfferedWidgets::new(widgets));
    widgets.filter(|_| read.wrong.is_empty()).ok_or(read.wrong)
}

/// What was found wrong while reading the settings of something.
struct Read {
    /// What it is.
    of: &'static str,
    wrong: Vec<(String, InvalidValue)>,
}

impl Read {
    const fn of(of: &'static str) -> Self {
        let wrong = Vec::new();
        Self { of, wrong }
    }

    /// The entries of the table at `place`.
    fn table<'a>(&mut self, place: &str, json: &'a Json) -> Vec<(String, &'a Json)> {
        let table = json.as_object().ok_or(InvalidValue::Malformed {
            reason: "must be a table",
        });
        let table = self.take(place, table).into_iter().flatten();
        table.map(|(key, value)| (key.clone(), value)).collect()
    }

    /// The offer at `place`.
    fn offer(&mut self, place: &str, json: &Json) -> Option<Offer> {
        let before = self.wrong.len();
        let (mut name, mut kinds) = (None, None);
        for (key, value) in self.table(place, json) {
            let inner = format!("{place}.{key}");
            match key.as_str() {
                "name" => name = Some(self.text(&inner, value, ShownText::NAME)),
                "kinds" => {
                    let malformed = || InvalidValue::Malformed {
                        reason: "must be a list of texts",
                    };
                    let list = value.as_array().ok_or_else(malformed);
                    let list = list.and_then(|list| {
                        let list = list.iter().map(|one| {
                            let text = one.as_str().ok_or_else(malformed);
                            text.and_then(OfferedFor::parse)
                        });
                        list.collect::<Result<Vec<_>, _>>()
                    });
                    kinds = Some(self.take(&inner, list));
                }
                _ => self.unknown(inner),
            }
        }
        let missing = [("name", name.is_none()), ("kinds", kinds.is_none())];
        let missing = missing.into_iter().filter(|(_, missing)| *missing);
        let missing = missing.map(|(key, _)| {
            let reason = "is required";
            (format!("{place}.{key}"), InvalidValue::Malformed { reason })
        });
        if self.wrong.len() == before {
            self.wrong.extend(missing);
        }
        let (name, kinds) = name.flatten().zip(kinds.flatten())?;
        self.take(&format!("{place}.kinds"), Offer::new(name, kinds))
    }

    /// The locations or regions, whichever `key` says.
    fn places(&mut self, key: &str, json: &Json) -> Locations {
        let places = self.described(key, json, LocationName::new);
        self.take(key, Locations::new(places)).unwrap_or_default()
    }

    /// The description of each entry of the table at `key`, whose names `named` reads.
    fn described<N: Ord>(
        &mut self,
        key: &str,
        json: &Json,
        named: fn(&str) -> Result<N, InvalidValue>,
    ) -> BTreeMap<N, ShownText> {
        let entries = self.table(key, json).into_iter();
        let entries = entries.filter_map(|(name, described)| {
            let place = place(key, &name);
            let name = self.take(&place, named(&name));
            name.zip(self.description(&place, described))
        });
        entries.collect()
    }

    /// The description of what is at `place`.
    fn description(&mut self, place: &str, json: &Json) -> Option<ShownText> {
        let before = self.wrong.len();
        let mut description = None;
        for (key, value) in self.table(place, json) {
            let inner = format!("{place}.{key}");
            if key == "description" {
                description = self.text(&inner, value, ShownText::DESCRIPTION);
            } else {
                self.unknown(inner);
            }
        }
        if description.is_none() && self.wrong.len() == before {
            let reason = "is required";
            let missing = InvalidValue::Malformed { reason };
            self.wrong.push((format!("{place}.description"), missing));
        }
        description
    }

    /// The text at `place`, of at most `most` characters.
    fn text(&mut self, place: &str, json: &Json, most: usize) -> Option<ShownText> {
        let text = json.as_str().ok_or(InvalidValue::Malformed {
            reason: "must be text",
        });
        self.take(place, text.and_then(|text| ShownText::new(text, most)))
    }

    fn unknown(&mut self, key: String) {
        let reason = if self.of == "widgets" {
            "is no setting of widgets"
        } else {
            "is no setting of templates"
        };
        self.wrong.push((key, InvalidValue::Malformed { reason }));
    }

    /// The value, or `None` with its error kept for `place`.
    fn take<T>(&mut self, place: &str, value: Result<T, InvalidValue>) -> Option<T> {
        value
            .map_err(|error| self.wrong.push((place.to_owned(), error)))
            .ok()
    }
}

/// The place of `name` in the table at `key`, which is none for the whole.
fn place(key: &str, name: &str) -> String {
    if key.is_empty() {
        name.to_owned()
    } else {
        format!("{key}.{name}")
    }
}

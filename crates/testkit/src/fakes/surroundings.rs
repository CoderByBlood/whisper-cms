//! The fake of the `Surroundings` port.

use std::collections::BTreeMap;

use application::extensions::{LookupRefusal, Surroundings};
use domain::theme::{Lookup, LookupLimits};

/// Answers the lookups that it was told of, and every other one with `null`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FakeSurroundings {
    found: BTreeMap<String, String>,
    assets: BTreeMap<String, String>,
    asked: Vec<String>,
}

impl FakeSurroundings {
    /// A fake that answers `lookup` with `json`.
    #[must_use]
    pub fn finding(mut self, lookup: &str, json: &str) -> Self {
        self.found.insert(lookup.to_owned(), json.to_owned());
        self
    }

    /// A fake whose asset `name` is at `address`.
    #[must_use]
    pub fn asset_at(mut self, name: &str, address: &str) -> Self {
        self.assets.insert(name.to_owned(), address.to_owned());
        self
    }

    /// The lookups that it answered, in order.
    #[must_use]
    pub fn asked(&self) -> &[String] {
        &self.asked
    }
}

impl Surroundings for FakeSurroundings {
    fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        if self.asked.len() >= LookupLimits::LOOKUPS {
            return Err(LookupRefusal::Enough);
        }
        Lookup::parse(lookup)?;
        let lookup = String::from_utf8_lossy(lookup).into_owned();
        let found = self.found.get(&lookup).map_or("null", String::as_str);
        self.asked.push(lookup);
        Ok(found)
    }

    fn asset(&self, name: &str) -> Option<&str> {
        self.assets.get(name).map(String::as_str)
    }
}

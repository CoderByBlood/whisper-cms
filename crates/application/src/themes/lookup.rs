//! What the handler of a theme asks while it runs (specs/025-theme-runtime contracts/host-interface.md).

use domain::feed::Identity;
use domain::template::Value;
use domain::theme::{AssetAddresses, to_json};

use crate::content::{Asked, Asking};
use crate::extensions::{LookupRefusal, Surroundings};
use crate::index::ContentIndex;
use crate::markup::ContentMarkup;
use crate::places::Places;
use crate::serving::RenderedItems;
use crate::telemetry::Metrics;

/// Answers the lookups of one call of a handler, and keeps what they gave for its template.
pub(super) struct OfTheme<'a, I, K, P, M, Q: Places> {
    asking: Asking<'a, I, K, P, M, Q>,
    assets: &'a AssetAddresses,
    pub(super) asked: Asked,
    /// What each lookup gave, if anything.
    pub(super) lookups: Vec<Option<Value>>,
    /// The identities of the items in them, for a feed.
    pub(super) entries: Vec<Identity>,
    /// The last of them, as JSON.
    json: String,
}

impl<'a, I, K, P, M, Q: Places> OfTheme<'a, I, K, P, M, Q> {
    /// Nothing was asked yet.
    pub(super) fn new(asking: Asking<'a, I, K, P, M, Q>, assets: &'a AssetAddresses) -> Self {
        Self {
            asking,
            assets,
            asked: Asked::default(),
            lookups: Vec::new(),
            entries: Vec::new(),
            json: String::new(),
        }
    }
}

impl<I, K, P, M, Q> Surroundings for OfTheme<'_, I, K, P, M, Q>
where
    Q: Places,
    I: ContentIndex,
    K: RenderedItems,
    P: ContentMarkup,
    M: Metrics,
{
    fn find(&mut self, lookup: &[u8]) -> Result<&str, LookupRefusal> {
        let name = format!("lookup.{}", self.lookups.len() + 1);
        let found = self.asking.find(lookup, &mut self.asked, |found| {
            found.map_or_else(|| "null".to_owned(), |found| to_json(&found.value, &name))
        });
        found.map(|(json, found)| {
            self.json = json;
            let (value, identities) = found.map(|one| (one.value, one.identities)).unzip();
            self.lookups.push(value);
            self.entries.extend(identities.into_iter().flatten());
            self.json.as_str()
        })
    }

    fn asset(&self, name: &str) -> Option<&str> {
        self.assets.get(name)
    }
}

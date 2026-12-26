//! The components that the plugins of a site have together.

use std::collections::{BTreeMap, BTreeSet};

use super::name::ComponentTag;
use super::offered::{Component, OfferedComponents};
use crate::configuration::Fingerprint;
use crate::policy::ExtensionId;

/// The components in force on a site, by their tags. The same plugins give the same, in whatever order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Components {
    plugins: BTreeSet<ExtensionId>,
    all: BTreeMap<ComponentTag, (ExtensionId, Component)>,
    taken: BTreeMap<ComponentTag, BTreeSet<ExtensionId>>,
}

/// What a tag leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found<'a> {
    /// This component of this plugin.
    Component(&'a ExtensionId, &'a Component),
    /// Nothing, as each of these plugins has it, and none can be preferred.
    Taken(&'a BTreeSet<ExtensionId>),
    /// Nothing: this plugin has components, and no such one.
    Unknown(&'a ExtensionId),
    /// Nothing: no plugin with components is there whose it could be.
    Missing,
}

impl Components {
    /// Those of a site whose plugins have no components.
    pub const NONE: &'static Self = &Self {
        plugins: BTreeSet::new(),
        all: BTreeMap::new(),
        taken: BTreeMap::new(),
    };

    /// The components of `plugins`, which are all sound and trusted plugins of a site with what each offers. A tag
    /// that two of them have leads to neither (research R1). One without components is as one that is not there.
    #[must_use]
    pub fn new(plugins: impl IntoIterator<Item = (ExtensionId, OfferedComponents)>) -> Self {
        let plugins: BTreeMap<_, _> = plugins
            .into_iter()
            .filter(|(_, offered)| !offered.is_empty())
            .map(|(id, offered)| (id, offered.all().to_vec()))
            .collect();
        Self::of(plugins)
    }

    /// The components of `plugins`.
    fn of(plugins: BTreeMap<ExtensionId, Vec<Component>>) -> Self {
        let mut site = Self::default();
        for (id, offered) in plugins {
            // One without a tag was refused with its manifest.
            let tagged = offered.into_iter().filter_map(|component| {
                let tag = ComponentTag::of(&id, component.name()).ok();
                tag.map(|tag| (tag, component))
            });
            for (tag, component) in tagged {
                if let Some(owners) = site.taken.get_mut(&tag) {
                    owners.insert(id.clone());
                } else if let Some((other, _)) = site.all.remove(&tag) {
                    site.taken.insert(tag, BTreeSet::from([other, id.clone()]));
                } else {
                    site.all.insert(tag, (id.clone(), component));
                }
            }
            site.plugins.insert(id);
        }
        site
    }

    /// What `tag` leads to.
    #[must_use]
    pub fn find(&self, tag: &ComponentTag) -> Found<'_> {
        if let Some((id, component)) = self.all.get(tag) {
            Found::Component(id, component)
        } else if let Some(owners) = self.taken.get(tag) {
            Found::Taken(owners)
        } else {
            let of = |id: &&ExtensionId| tag.is_of(id);
            let plugins = self.plugins.iter().filter(of);
            let longest = plugins.max_by_key(|id| ComponentTag::prefix(id).len());
            longest.map_or(Found::Missing, Found::Unknown)
        }
    }

    /// Every component with its tag and its plugin, in the order of the tags.
    pub fn all(&self) -> impl Iterator<Item = (&ComponentTag, &ExtensionId, &Component)> {
        let all = self.all.iter();
        all.map(|(tag, (id, component))| (tag, id, component))
    }

    /// The tags that lead to a component, in order.
    pub fn tags(&self) -> impl Iterator<Item = &ComponentTag> {
        self.all.keys()
    }

    /// The tags that several plugins have, with these plugins.
    pub fn taken(&self) -> impl Iterator<Item = (&ComponentTag, &BTreeSet<ExtensionId>)> {
        self.taken.iter()
    }

    /// Whether no tag leads to a component.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The digest of the declarations in force: rendered content is right only for those it was made with
    /// (research R9).
    #[must_use]
    pub fn digest(&self) -> Fingerprint {
        let all = self.all.iter();
        let lines = all.map(|(tag, (_, component))| (tag.to_string(), component.to_toml()));
        Fingerprint::of_lines(b"whispercms-components\n", lines)
    }
}

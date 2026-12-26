//! What `whisper component list` tells: the components that a site has, and where its content uses them
//! (specs/036-content-components contracts/whisper-cli.md).

use std::collections::{BTreeMap, BTreeSet};

use domain::component::{Component, ComponentTag, Components, Found};

use super::review::place;
use crate::configuration::walk::{shown, suggestion};
use crate::content::CheckedContent;
use crate::markup::Used;

/// A component that a site has, or one that only its content names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedComponent {
    /// Its tag.
    pub tag: ComponentTag,
    /// What it is, with the plugin that it is of; nothing for one that no plugin has, or that several have.
    pub component: Option<(String, Component)>,
    /// Each place where it is used, as `content/posts/hello.md:14:1`, in the order of the files.
    pub places: Vec<String>,
    /// In how many files it is used.
    pub files: usize,
}

/// Neither a plugin nor the content has the component that was asked for.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("there is no component `{name}`, and nothing uses one{}", did_you_mean(near.as_deref()))]
pub struct UnknownComponent {
    /// What was asked for.
    pub name: String,
    /// The name most like it, if there is one.
    pub near: Option<String>,
}

/// The question whether `near` was meant.
fn did_you_mean(near: Option<&str>) -> String {
    near.map_or_default(|near| format!("; did you mean `{near}`?"))
}

/// The components of a site that has `components`, in the order of their tags, each with where `content` uses it; or
/// only the one that `only` names, which can also be one that content uses and that is missing.
///
/// # Errors
///
/// [`UnknownComponent`] if neither has the one that `only` names.
pub fn list(
    components: &Components,
    content: &CheckedContent,
    only: Option<&str>,
) -> Result<Vec<ListedComponent>, UnknownComponent> {
    let mut used: BTreeMap<&ComponentTag, (Vec<String>, BTreeSet<&str>)> = BTreeMap::new();
    for (document, one) in content.used() {
        if let Used::Component(tag) = &one.used {
            let (places, files) = used.entry(tag).or_default();
            places.push(place(document, one.position));
            files.insert(&document.path);
        }
    }
    let listed = |tag: &ComponentTag| {
        let (places, files) = used.get(tag).cloned().unwrap_or_default();
        let component = match components.find(tag) {
            Found::Component(plugin, component) => Some((plugin.to_string(), component.clone())),
            _ => None,
        };
        ListedComponent {
            tag: tag.clone(),
            component,
            places,
            files: files.len(),
        }
    };
    let Some(name) = only else {
        return Ok(components.tags().map(listed).collect());
    };
    let known = || components.tags().chain(used.keys().copied());
    let lower = name.to_ascii_lowercase();
    if let Some(tag) = known().find(|tag| tag.as_str() == lower) {
        return Ok(vec![listed(tag)]);
    }
    let near = suggestion(&lower, known().map(ComponentTag::as_str));
    Err(UnknownComponent {
        name: shown(name),
        near: near.map(str::to_owned),
    })
}

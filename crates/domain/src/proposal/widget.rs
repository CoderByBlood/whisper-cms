//! What a plugin gives for a widget that an owner may have placed (specs/035-theme-regions-widgets research
//! R8).

use serde_json::{Map, Value as Json};

use super::insertion::{self, Condition};
use super::{ProposalLimits, ProposalRefusal};
use crate::configuration::BaseAddress;
use crate::html::has_identifiers;
use crate::template::CleanedHtml;
use crate::theme::PageKind;
use crate::widget::{Title, WidgetName};

/// The content of one of the plugin's widgets, for one page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WidgetProposal {
    name: WidgetName,
    title: Option<Title>,
    html: CleanedHtml,
    condition: Condition,
}

impl WidgetProposal {
    /// The plugin's name for the widget. Whether it declares one of that name is not known here.
    #[must_use]
    pub const fn name(&self) -> &WidgetName {
        &self.name
    }

    /// Its title, unless the owner says otherwise.
    #[must_use]
    pub const fn title(&self) -> Option<&Title> {
        self.title.as_ref()
    }

    /// What it shows: HTML that content may have, without an `id`.
    #[must_use]
    pub const fn html(&self) -> &CleanedHtml {
        &self.html
    }

    /// Whether it is for a page of `kind`, which an address of the theme's own does not have, that was
    /// asked for at `path`.
    #[must_use]
    pub fn applies(&self, kind: Option<&PageKind>, path: &str) -> bool {
        self.condition.meets(kind, path)
    }

    /// The proposal as a module writes it, with the HTML that cleaning gave.
    pub(super) fn to_json(&self) -> Json {
        let title = self.title.as_ref();
        let title = title.map(|title| ("title", Json::from(title.as_str())));
        let html = ("html", Json::from(self.html.as_str()));
        let when = self.condition.to_json().map(|when| ("when", when));
        let name = ("widget", Json::from(self.name.as_str()));
        insertion::object([name].into_iter().chain(title).chain([html]).chain(when))
    }
}

/// What a module writes of a widget, before its HTML is looked at.
pub(super) struct Written {
    name: WidgetName,
    title: Option<Title>,
    html: String,
    condition: Condition,
}

/// Reads what a module gives for the widget `name`, with its other `fields`, on the site at `base`.
pub(super) fn parse(
    name: &Json,
    mut fields: Map<String, Json>,
    base: &BaseAddress,
) -> Result<Written, ProposalRefusal> {
    let title = fields.remove("title");
    let html = fields.remove("html");
    let condition = insertion::condition(fields.remove("when"), base.path(), false)?;
    let (Some(name), Some(Json::String(html)), true) = (name.as_str(), html, fields.is_empty())
    else {
        return Err(ProposalRefusal::Malformed);
    };
    let title = match title {
        None => None,
        Some(Json::String(title)) => Some(Title::new(&title).map_err(|_| ProposalRefusal::Value)?),
        Some(_) => return Err(ProposalRefusal::Malformed),
    };
    Ok(Written {
        name: WidgetName::new(name).map_err(|_| ProposalRefusal::Value)?,
        title,
        html,
        condition,
    })
}

impl Written {
    /// The proposal with the HTML that `clean` gives, which may be shown at any place of a page and more than
    /// once. HTML with nothing in it is fine: there is nothing to show then.
    pub(super) fn cleaned(
        self,
        clean: impl FnOnce(&str) -> Option<String>,
    ) -> Result<WidgetProposal, ProposalRefusal> {
        let fits = |html: &str| html.len() <= ProposalLimits::INSERTION;
        if !fits(&self.html) {
            return Err(ProposalRefusal::TooLarge);
        }
        let html = if self.html.is_empty() {
            self.html
        } else {
            clean(&self.html).ok_or(ProposalRefusal::Markup)?
        };
        if has_identifiers(&html) {
            Err(ProposalRefusal::Markup)
        } else if !fits(&html) {
            Err(ProposalRefusal::TooLarge)
        } else {
            Ok(WidgetProposal {
                name: self.name,
                title: self.title,
                html: CleanedHtml::written(html),
                condition: self.condition,
            })
        }
    }
}

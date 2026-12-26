//! Collecting what plugins propose for an answer, deciding what becomes of it, and applying it
//! (specs/026-plugin-response-proposals). What a proposal may be, `domain::proposal` says.

mod apply;
mod collect;
mod menus;
mod ports;
mod trace;
mod widgets;

use std::collections::BTreeSet;

use domain::configuration::BaseAddress;
use domain::html::PermittedHtml;
use domain::policy::ExtensionId;
use domain::proposal::{AcceptanceRules, Detour, MenuProposal, WidgetProposal};
use domain::theme::Locations;
use domain::widget::PluginWidget;

pub use apply::{Judgement, judge};
pub(crate) use collect::{Collected, Collector};
pub use menus::decide_entries;
pub use ports::{InsertionMarkup, KeptSnippets, PagePlaces};
pub(crate) use trace::RequestTrace;
pub use widgets::decide_widgets;

use crate::themes::SitePage;

/// What proposals are checked and judged with, which does not change while a server runs. `X` reads
/// HTML, and `K` keeps cleaned snippets.
#[derive(Debug)]
pub struct Proposing<X, K> {
    /// What the active theme accepts; `None` without an active theme, and then nothing is applied.
    pub rules: Option<AcceptanceRules>,
    /// Where the active theme shows menus.
    pub locations: Locations,
    /// The widgets of plugins that the site has placed in regions of the active theme.
    pub placed: BTreeSet<PluginWidget>,
    /// Where the site is.
    pub base: BaseAddress,
    /// The HTML that the site permits in content.
    pub html: PermittedHtml,
    /// How the server shows what plugins do.
    pub mode: Mode,
    /// Reads HTML.
    pub markup: X,
    /// Keeps what cleaning gave.
    pub snippets: K,
}

/// How a server shows what plugins do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Not at all: the server has visitors.
    #[default]
    Serving,
    /// In headers of each answer, for who develops a plugin or a theme.
    Development {
        /// Whether what is accepted is only told, and not applied.
        dry_run: bool,
    },
}

impl Mode {
    /// Whether answers show what plugins do.
    #[must_use]
    pub const fn traces(self) -> bool {
        matches!(self, Self::Development { .. })
    }

    /// Whether accepted proposals are applied.
    #[must_use]
    pub const fn applies(self) -> bool {
        !matches!(self, Self::Development { dry_run: true })
    }
}

/// What plugins proposed for a visitor before there is a page, in the order in which one goes before another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BeforePage {
    /// What the visitor gets instead of the page.
    pub detour: Option<Detour>,
    /// The entries to add to the menus of the page. Which of them it gets, [`decide_entries`] says.
    pub entries: Vec<MenuProposal>,
    /// The widgets to show in the regions of the page, each with its plugin. Which of them it gets,
    /// [`decide_widgets`] says.
    pub widgets: Vec<(ExtensionId, WidgetProposal)>,
}

/// What was made for a visitor, as far as proposals matter to it.
#[derive(Debug)]
pub enum Made<'a> {
    /// A page of the theme, to which proposals can be applied.
    Page(&'a mut SitePage),
    /// Another address to ask at, as the theme says at this route, or a plugin when there is none.
    Detour(Option<&'a str>),
    /// What an endpoint of a plugin answered. No proposal applies to it.
    Endpoint,
    /// Anything else. No proposal applies to it.
    Other,
}

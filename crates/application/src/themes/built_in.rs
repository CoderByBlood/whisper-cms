//! The pages that show a site when no theme does (research R19).

use std::path::Path;

use domain::configuration::TimeZoneName;
use domain::feed::FeedFormat;
use domain::template::{RenderFailure, TemplateLanguage, TemplateName, Value};
use domain::theme::PageKind;

use crate::feeds::plain;
use crate::telemetry::Metrics;
use crate::templates::{RenderSettings, TemplateEngine, TemplateSource, render};

/// What a built-in page can get beside the site and what was found: `menu` and `discovery`.
pub type Beside = [(&'static str, Option<Value>); 2];

/// The compiled templates of the built-in pages, with what they share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltInPages<T> {
    templates: T,
    item: TemplateName,
    listing: TemplateName,
    search: TemplateName,
    not_found: TemplateName,
    rss: TemplateName,
    atom: TemplateName,
}

impl<T> BuiltInPages<T> {
    /// Compiles `sources`, each the name of a template and its text. `None` when they do not compile,
    /// or `item`, `listing`, `search`, `not-found`, `feed.rss.xml`, or `feed.atom.xml` is not among them.
    #[must_use]
    pub fn compile<E: TemplateEngine<Templates = T>>(
        engine: &E,
        sources: &[(&str, &str)],
    ) -> Option<Self> {
        let texts: Vec<(TemplateName, &str)> = sources
            .iter()
            .filter_map(|(name, text)| TemplateName::new(name).ok().map(|name| (name, *text)))
            .collect();
        let sources: Vec<TemplateSource<'_>> = texts
            .iter()
            .map(|(name, text)| TemplateSource {
                name,
                file: Path::new(name.as_str()),
                text: text.as_bytes(),
                original: false,
            })
            .collect();
        let templates = engine
            .compile(TemplateLanguage::Jinja, &sources, &[])
            .ok()?;
        let find = |wanted: &str| {
            let mut all = engine.names(&templates);
            all.find(|name| name.as_str() == wanted).cloned()
        };
        let found = [
            find("item"),
            find("listing"),
            find("search"),
            find("not-found"),
            find("feed.rss.xml"),
            find("feed.atom.xml"),
        ];
        let [
            Some(item),
            Some(listing),
            Some(search),
            Some(not_found),
            Some(rss),
            Some(atom),
        ] = found
        else {
            return None;
        };
        Some(Self {
            templates,
            item,
            listing,
            search,
            not_found,
            rss,
            atom,
        })
    }

    /// The template that shows pages of `kind`.
    const fn template(&self, kind: &PageKind) -> &TemplateName {
        match kind {
            PageKind::Post | PageKind::Page | PageKind::Item(_) => &self.item,
            PageKind::Search => &self.search,
            PageKind::NotFound => &self.not_found,
            PageKind::Feed(FeedFormat::Rss) => &self.rss,
            PageKind::Feed(FeedFormat::Atom) => &self.atom,
            _ => &self.listing,
        }
    }

    /// The page of `kind`, which shows `found` of `site`, and what is `beside` it: in its header the entries of a
    /// menu, and in its head what it tells search engines. Nothing of an extension or of its package is used.
    ///
    /// # Errors
    ///
    /// Why the rendering stopped.
    pub fn render<E: TemplateEngine<Templates = T>>(
        &self,
        engine: &E,
        metrics: &impl Metrics,
        kind: &PageKind,
        (found, site, beside): (&Value, &Value, Beside),
        time_zone: &TimeZoneName,
    ) -> Result<String, RenderFailure> {
        let found = match kind {
            PageKind::Feed(_) => plain(found),
            _ => found.clone(),
        };
        let beside = beside.into_iter();
        let beside = beside.filter_map(|(name, value)| value.map(|value| (name, value)));
        let context = [("site", site.clone()), ("found", found)];
        let context = Value::fields(context.into_iter().chain(beside));
        let settings = RenderSettings::new(time_zone);
        let (templates, name) = (&self.templates, self.template(kind));
        let theme = &"built-in";
        render(
            engine,
            metrics,
            &|_, _| theme,
            templates,
            name,
            &context,
            &settings,
        )
    }
}

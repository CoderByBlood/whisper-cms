//! `whisper theme names`: the names of the templates that an address of a site could be shown with, in the
//! order in which they are tried, and which of them the site's theme has, for the author of that theme
//! (specs/032-default-theme FR-020, contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use adapter_cache::MemoryItems;
use adapter_config::TomlFiles;
use adapter_markup::Markdown;
use adapter_templates::{Compiled, Templates};
use adapter_wasm::WasmModules;
use application::configuration::load_site;
use application::extensions::{Addressed, TrialSite, page_names, try_templates};
use application::telemetry::Metrics;
use application::templates::TemplateEngine as _;
use application::themes::ResolvedTheme;
use domain::extension::{EXTENSIONS_DIRECTORY, Manifest};
use domain::policy::ExtensionId;
use domain::template::TemplateName;
use jiff::Timestamp;
use serde_json::{Value, json};

use crate::cli::ThemeNamesArgs;
use crate::component;
use crate::extension::install::site_of;
use crate::extension::report::{Done, Refusal, finish};
use crate::extension::test::{RENDERED_BYTES, indexed, media};
use crate::extension::{ports, resolved};
use crate::parent;
use crate::report::ExitStatus;

/// What the files that have problems belong to.
const SITE: &str = "the site";

/// `whisper theme names`.
pub fn run(args: &ThemeNamesArgs, metrics: &impl Metrics) -> ExitStatus {
    finish(args.format, tell(args, metrics))
}

/// The theme of a site.
pub(crate) struct Theme {
    /// What it says, together with its parent if it has one.
    pub(crate) manifest: Manifest,
    templates: Option<Arc<Compiled>>,
    /// Its parent, and whose each template is.
    parent: Option<ResolvedTheme<()>>,
}

impl Theme {
    /// The theme that has the template `name`, if it is there.
    fn of(&self, name: &TemplateName) -> Option<&ExtensionId> {
        let templates = self.templates.as_ref();
        templates.filter(|all| Templates.has(all, name)).map(|_| {
            let whose = self.parent.as_ref().and_then(|theme| {
                let part = theme.origins.get(name);
                part.map(|((), origin)| theme.theme_of(origin))
            });
            whose.unwrap_or(self.manifest.id())
        })
    }
}

/// The theme `id` in the site at `place`.
pub(crate) fn theme_of(
    place: &Path,
    id: &ExtensionId,
    metrics: &impl Metrics,
) -> Result<Theme, Refusal> {
    let folder = place
        .join(EXTENSIONS_DIRECTORY)
        .join(id.publisher().as_str())
        .join(id.name().as_str());
    if parent::of(&folder).is_some() {
        let (child, parent) = parent::installed(&folder, place)?;
        let mut theme = parent::joined(&child, &parent)?;
        return Ok(Theme {
            manifest: theme.manifest(child.manifest().clone(), parent.manifest()),
            templates: theme.templates.take(),
            parent: Some(theme.without_templates()),
        });
    }
    try_templates(&ports(&WasmModules::default(), metrics), &folder)
        .map(|(manifest, templates, _)| Theme {
            manifest,
            templates: templates.map(Arc::new),
            parent: None,
        })
        .map_err(|error| Refusal::of_check(&folder, error))
}

/// What is at the address that `args` name.
fn tell(args: &ThemeNamesArgs, metrics: &impl Metrics) -> Result<Done, Refusal> {
    let named = site_of(args.site.as_deref(), &args.instance, metrics)?;
    let place = resolved(&named).map_err(|error| Refusal::no_folder(&named, &error))?;
    let (site, _) = load_site(&TomlFiles, metrics, &place)
        .map_err(|invalid| Refusal::invalid_files("invalid-site", invalid, SITE))?;
    let theme = { site.theme() }.map(|id| theme_of(&place, id, metrics));
    let theme = theme.transpose()?;
    let offered = component::of_folder((&place, &site), metrics);
    let (_folder, index) = indexed(&place, offered.rules(&site), SITE, metrics)?;
    let trial = TrialSite {
        engine: &Templates,
        index: &index,
        site: &site,
        components: &offered.components,
        library: &offered.library,
        rendered: &MemoryItems::new(RENDERED_BYTES),
        markup: &Markdown,
        built_in: &crate::serve::PAGES,
        media: &media(&place),
        icon: None,
        kept_out: false,
    };
    let manifest = theme.as_ref().map(|theme| &theme.manifest);
    let asked = (args.address.as_str(), Timestamp::now());
    // The index was made just now, from what is there.
    let unread = format!("{}: the site cannot be read", place.display());
    page_names(&trial, manifest, metrics, asked)
        .map(|addressed| report(&args.address, theme.as_ref(), addressed))
        .or(Err(Refusal::new(
            ExitStatus::InvalidInput,
            "invalid-site",
            unread,
        )))
}

/// The report on what is `addressed` by `address`, on a site that `theme` shows.
fn report(address: &str, theme: Option<&Theme>, addressed: Addressed) -> Done {
    let manifest = theme.map(|theme| &theme.manifest);
    let id = manifest.map(|manifest| manifest.id().to_string());
    let of = |name: &TemplateName| theme.and_then(|theme| theme.of(name));
    let has = |name: &TemplateName| of(name).is_some();
    let parent = theme.and_then(|theme| theme.parent.as_ref());
    let parent = parent.map(|theme| theme.code.0.to_string());
    let done = |outcome, said: String, to: Option<String>| {
        let about = [
            ("address", json!(address)),
            ("theme", json!(id)),
            ("parent", json!(parent)),
            ("names", json!([])),
            ("used", Value::Null),
        ];
        let to = to.map(|to| ("to", Value::String(to)));
        Done {
            text: format!("{address}  {said}\n"),
            outcome,
            fields: about.into_iter().chain(to).collect(),
        }
    };
    let (names, found) = match addressed {
        Addressed::Page { names, found } => (names, found),
        Addressed::Named(target) => {
            let said = target.as_ref().map_or_else(
                || "a feed: the theme names its template".to_owned(),
                |route| format!("the theme's own address {route}: the theme names its template"),
            );
            return done("named-by-theme", said, None);
        }
        Addressed::Elsewhere(to) => {
            return done("redirect", format!("leads to {to}"), Some(to));
        }
        Addressed::File => return done("file", "a file of the site".to_owned(), None),
    };
    let chosen = manifest.is_none_or(|manifest| manifest.templates.hierarchy);
    let used = names.iter().find(|name| chosen && has(name));
    let mut text = if found {
        String::new()
    } else {
        "nothing is at this address\n".to_owned()
    };
    for name in &names {
        let state = match (has(name), used == Some(name)) {
            (_, true) => "used",
            (true, _) => "there",
            _ => "-",
        };
        // Without a parent, all are of the one theme.
        let of = of(name).filter(|_| parent.is_some());
        let of = of.map_or_else(String::new, |theme| format!("  from {theme}"));
        let _ = writeln!(text, "{state:<5}  {name}{of}");
    }
    text.push_str(match (&id, chosen) {
        (None, _) => "The site names no theme, so it has none of them.\n",
        (_, false) => {
            "The site's theme names its templates itself, so which one it uses is not told here.\n"
        }
        // One that leaves the choice to WhisperCMS has `index`, the last name of each list.
        _ => "",
    });
    let listed = names.iter().map(|name| {
        let theme = of(name).map(ToString::to_string);
        json!({ "name": name.to_string(), "there": has(name), "theme": theme })
    });
    Done {
        text,
        outcome: if found { "page" } else { "not-found" },
        fields: json!({
            "address": address,
            "theme": id,
            "parent": parent,
            "names": listed.collect::<Vec<_>>(),
            "used": used.map(ToString::to_string),
        }),
    }
}

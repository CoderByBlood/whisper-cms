//! `whisper theme names`: the names of the templates that an address of a site could be shown with, in the
//! order in which they are tried, and which of them the site's theme has, for the author of that theme
//! (specs/032-default-theme FR-020, contracts/whisper-cli.md).

use std::fmt::Write as _;
use std::path::Path;

use adapter_cache::MemoryItems;
use adapter_config::TomlFiles;
use adapter_markup::Markdown;
use adapter_templates::{Compiled, Templates};
use adapter_wasm::WasmModules;
use application::configuration::load_site;
use application::extensions::{Addressed, TrialSite, page_names, try_templates};
use application::telemetry::Metrics;
use application::templates::TemplateEngine as _;
use domain::extension::{EXTENSIONS_DIRECTORY, Manifest};
use domain::policy::ExtensionId;
use domain::template::TemplateName;
use jiff::Timestamp;
use serde_json::{Value, json};

use crate::cli::ThemeNamesArgs;
use crate::extension::install::site_of;
use crate::extension::report::{Done, Refusal, finish};
use crate::extension::test::{RENDERED_BYTES, indexed, media};
use crate::extension::{ports, resolved};
use crate::report::ExitStatus;

/// What the files that have problems belong to.
const SITE: &str = "the site";

/// `whisper theme names`.
pub fn run(args: &ThemeNamesArgs, metrics: &impl Metrics) -> ExitStatus {
    finish(args.format, tell(args, metrics))
}

/// The manifest and the templates of the theme `id` in the site at `place`.
fn theme_of(
    place: &Path,
    id: &ExtensionId,
    metrics: &impl Metrics,
) -> Result<(Manifest, Option<Compiled>), Refusal> {
    let folder = place
        .join(EXTENSIONS_DIRECTORY)
        .join(id.publisher().as_str())
        .join(id.name().as_str());
    try_templates(&ports(&WasmModules::default(), metrics), &folder)
        .map(|(manifest, templates, _)| (manifest, templates))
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
    let (_folder, index) = indexed(&place, &site, SITE, metrics)?;
    let trial = TrialSite {
        engine: &Templates,
        index: &index,
        site: &site,
        rendered: &MemoryItems::new(RENDERED_BYTES),
        markup: &Markdown,
        built_in: &crate::serve::PAGES,
        media: &media(&place),
    };
    let manifest = theme.as_ref().map(|(manifest, _)| manifest);
    let asked = (args.address.as_str(), Timestamp::now());
    let templates = theme.as_ref().and_then(|(_, templates)| templates.as_ref());
    let has = |name: &TemplateName| templates.is_some_and(|all| Templates.has(all, name));
    // The index was made just now, from what is there.
    let unread = format!("{}: the site cannot be read", place.display());
    page_names(&trial, manifest, metrics, asked)
        .map(|addressed| report(&args.address, manifest, addressed, has))
        .or(Err(Refusal::new(
            ExitStatus::InvalidInput,
            "invalid-site",
            unread,
        )))
}

/// The report on what is `addressed` by `address`, where the theme of `manifest` `has` some templates.
fn report(
    address: &str,
    manifest: Option<&Manifest>,
    addressed: Addressed,
    has: impl Fn(&TemplateName) -> bool,
) -> Done {
    let id = manifest.map(|manifest| manifest.id().to_string());
    let done = |outcome, said: String, to: Option<String>| {
        let about = [
            ("address", json!(address)),
            ("theme", json!(id)),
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
        let _ = writeln!(text, "{state:<5}  {name}");
    }
    text.push_str(match (&id, chosen) {
        (None, _) => "The site names no theme, so it has none of them.\n",
        (_, false) => {
            "The site's theme names its templates itself, so which one it uses is not told here.\n"
        }
        // One that leaves the choice to WhisperCMS has `index`, the last name of each list.
        _ => "",
    });
    let listed =
        { names.iter() }.map(|name| json!({ "name": name.to_string(), "there": has(name) }));
    Done {
        text,
        outcome: if found { "page" } else { "not-found" },
        fields: json!({
            "address": address,
            "theme": id,
            "names": listed.collect::<Vec<_>>(),
            "used": used.map(ToString::to_string),
        }),
    }
}

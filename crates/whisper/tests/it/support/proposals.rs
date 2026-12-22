//! Plugins that propose, and sites with them, for the process tests of
//! specs/026-plugin-response-proposals.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::collections::BTreeSet;

use domain::extension::{Capability, EventName, Need};
use testkit::packages::{Package, modules};

use crate::extensions::acme;
use crate::site_repository::Site;
use crate::themes::{SCRIPTS, THEME, everything, shown, theme};

pub use EventName::{ContentResolved, RequestReceived, ResponseAnswering};

/// A page with a head and a body, and with text that looks like the end of either.
pub const PAGE: &str = "<!DOCTYPE html>\n<html lang=\"en\"><head><title>{{ found.kind }}</title>\
    <!-- </head> --><script>\"</head><body></body>\"</script></head>\n\
    <body class=\"</body>\"><h1>{{ found.item.title }}</h1>{{ found.item.body }}\
    <textarea></body></textarea></body></html>\n";

/// The module that proposes `proposals` at their events, and then does what `end` says. A script is
/// proposed with the function for scripts.
fn module(proposals: &[(EventName, &str)], end: &str) -> Vec<u8> {
    let proposals: Vec<_> = proposals
        .iter()
        .map(|(event, proposal)| {
            let script = proposal.contains("\"script\":");
            let function = if script { "script" } else { "response" };
            (*event, function, *proposal)
        })
        .collect();
    modules::proposing(&proposals, end)
}

/// The plugin `id` that proposes `proposals` at their events, and then does what `end` says, signed.
pub fn ending(id: &str, proposals: &[(EventName, &str)], end: &str) -> Package {
    let events: BTreeSet<_> = proposals.iter().map(|(event, _)| event.as_str()).collect();
    let plugin = Package::plugin(id, "1.0.0")
        .subscribing(&events.into_iter().collect::<Vec<_>>())
        .with("module.wasm", &module(proposals, end))
        .requesting(Capability::ObserveRequests, Need::Required)
        .requesting(Capability::ProposeResponses, Need::Optional)
        .requesting(Capability::AddScripts, Need::Optional);
    plugin.signed(&acme()).unwrap()
}

/// The plugin `id` that proposes `proposals` at their events.
pub fn plugin(id: &str, proposals: &[(EventName, &str)]) -> Package {
    ending(id, proposals, "")
}

/// The theme that shows everything on [`PAGE`], with `more` at the end of its manifest, signed.
pub fn page_theme(more: &str) -> Package {
    themed(&[&everything("page")], more)
}

/// The theme whose routes `GET fallback`, `GET post`, and `GET not-found` give these `answers`, as many
/// as there are, on [`PAGE`], with `more` at the end of its manifest, signed.
pub fn themed(answers: &[&str], more: &str) -> Package {
    let routes = ["GET fallback", "GET post", "GET not-found"];
    let routes: Vec<_> = routes.into_iter().take(answers.len()).collect();
    let theme = theme(&routes, &modules::answering(&[], answers));
    let theme = theme.with("templates/page.html", PAGE.as_bytes());
    let manifest = theme.text("extension.toml");
    let theme = theme.with("extension.toml", format!("{manifest}{more}").as_bytes());
    theme.signed(&acme()).unwrap()
}

/// A site that [`page_theme`] shows, with `plugins`, each granted everything, and scripts from
/// [`SCRIPTS`].
pub fn site(plugins: &[(&str, &Package)]) -> Site {
    site_of(&page_theme(""), plugins)
}

/// The same, shown by `theme`.
pub fn site_of(theme: &Package, plugins: &[(&str, &Package)]) -> Site {
    let packages: Vec<_> = Some((THEME, theme))
        .into_iter()
        .chain(plugins.iter().copied())
        .collect();
    shown(Some(THEME), &packages)
}

/// An insertion at `place` of what `rest` says.
pub fn insert(place: &str, rest: &str) -> String {
    format!(r#"{{"insert":"{place}",{rest}}}"#)
}

/// A proposed script from the granted addresses.
pub fn script() -> String {
    insert("body-end", &format!(r#""script":"{SCRIPTS}s.js""#))
}

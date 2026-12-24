//! Shows its settings, which the handler and the template read.

use whispercms::setting;
use whispercms::theme::{Answer, Request, Site};

setting! {
    /// The colour of links.
    pub Accent = "accent": color { default: "#336699" }
}
setting! { pub Columns = "columns": integer { min: 1, max: 6 } }

fn any(_: &Request, site: &impl Site) -> Answer {
    let columns = site.setting(&Columns).ok().flatten().unwrap_or(1);
    Answer::page("page").with("doubled", columns * 2)
}

whispercms::theme! {
    settings: [Accent, Columns],
    fallback: any,
}

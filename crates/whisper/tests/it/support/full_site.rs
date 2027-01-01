//! One site with everything that a complete one has, for the reference machine (docs/features.md, feature 117).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::fmt::Write as _;

use testkit::certificates::TestAuthority;
use testkit::git::Signer;

use crate::components::offering;
use crate::default_theme::add_to;
use crate::extension_load::commit;
use crate::extensions::{acme, publishers};
use crate::measuring::site_of;
use crate::sdk_serve::built;
use crate::searching::settings;
use crate::serve_https::BASE;
use crate::site_repository::Site;
use crate::words::{rank, word};

/// The posts of the site.
pub const POSTS: usize = 10_000;

/// Its host.
pub const HOST: &str = "example.com";

/// A sidebar with a widget of each kind.
const SIDEBAR: &str = r#"
[menu_locations]
primary = "main"
footer = "links"

[regions]
sidebar = [
  { widget = "search" },
  { widget = "recent-posts", count = 5, dates = true },
  { widget = "categories", counts = true },
  { widget = "tag-cloud", count = 45 },
  { widget = "archives", count = 12, counts = true },
  { widget = "menu", menu = "links", title = "Links" },
  { widget = "html", html = "<p>We sail.</p>" },
]
"#;

/// The menus: twenty entries at the top, and two at the foot.
fn menus() -> String {
    let mut menus = "\n[menus]\nmain = [\n  { front_page = true, label = \"Home\" },\n".to_owned();
    for at in 0..12 {
        let _ = writeln!(menus, "  {{ item = \"posts/p{at}\" }},");
    }
    for at in 0..7 {
        let _ = writeln!(menus, "  {{ term = \"tags:t{at}\" }},");
    }
    menus + "]\nlinks = [{ item = \"posts/p1\" }, { front_page = true, label = \"Home\" }]\n"
}

/// The body of the post `index`: 1,500 words, and a component of each sort among them.
fn body(index: usize) -> String {
    let mut state = 1 + 7919 * u64::try_from(index).unwrap();
    let mut text = |words: usize| {
        let mut text = String::new();
        for at in 1..=words {
            text.push_str(&word(rank(&mut state)));
            text.push_str(if at % 100 == 0 { ".\n\n" } else { " " });
        }
        text
    };
    let next = (index + 1) % POSTS;
    format!(
        "{}\n\n<acme-shop-facts time=\"25\" difficulty=\"easy\" />\n\n{}\n\n\
         <acme-shop-notice kind=\"warning\">\n\nPress <acme-shop-key>K</acme-shop-key>, see [it](p{next}.md).\n\n\
         </acme-shop-notice>\n\n{}\n\n\
         <acme-shop-picture file=\"../../media/picture.jpg\" alt=\"A boat\" />\n\n{}\n\n\
         Go <acme-shop-button to=\"p{next}.md\" label=\"on\" />.\n",
        text(400),
        text(400),
        text(400),
        text(300)
    )
}

/// The plugins that take part in requests, each with what it needs besides [`USUAL`] and the scripts it adds. Three
/// are for statistics, three for what a page shows, and one is for the single visitor.
const PLUGINS: [(&str, &str); 7] = [
    (
        "visits",
        "\"add-scripts\"]\nscripts = [\"https://stats.example/js/\"",
    ),
    ("speed", ""),
    (
        "campaigns",
        "\"add-scripts\"]\nscripts = [\"https://ads.example/tag/\"",
    ),
    ("comments", ""),
    ("related", "\"read-content\""),
    (
        "seo",
        "\"read-content\", \"read-settings\", \"guide-crawlers\"",
    ),
    ("welcome", ""),
];

/// What each of them is granted.
const USUAL: &str = "\"log\", \"observe-requests\", \"propose-responses\"";

/// The plugins that help authors, with components for their texts, and take no part in requests.
const FOR_AUTHORS: [&str; 3] = ["acme/shop", "acme/forms", "acme/tables"];

/// How many extensions the site has, its theme among them.
pub const EXTENSIONS: usize = PLUGINS.len() + FOR_AUTHORS.len() + 1;

/// The site, which believes `visitor` about who asks, and the certificate of the authority that a client has to
/// trust.
pub fn full_site(visitor: &str) -> (Site, String) {
    let toml = settings("en", "").replace("http://localhost:8080/", BASE) + &menus() + SIDEBAR;
    let site = site_of(&toml, POSTS, 10, body);
    add_to(&site);
    let (fixtures, authors) = (acme(), Signer::new(9).unwrap());
    let trusted = publishers(&[("fixtures", &fixtures), ("acme", &authors)]);
    let mut grants = "schema = 1\nkind = \"grants\"\n".to_owned();
    for (name, more) in PLUGINS {
        let _ = write!(
            grants,
            "\n[grants.\"fixtures/{name}\"]\ncapabilities = [{USUAL}, {more}]\n"
        );
    }
    site.commit(
        "main",
        &[
            ("policy/full-publishers.toml", trusted.as_bytes()),
            ("policy/full-grants.toml", grants.as_bytes()),
        ],
    );
    for id in FOR_AUTHORS {
        commit(&site, id, &offering(id).signed(&authors).unwrap());
    }
    for (name, _) in PLUGINS {
        commit(&site, &format!("fixtures/{name}"), &built("rust", name));
    }
    let authority = TestAuthority::new().unwrap();
    site.certificate("site", &authority.valid(&[HOST]).unwrap());
    site.server_settings(&format!(
        "trusted_proxies = [\"{visitor}\"]\n[server.certificate]\nchain = \"site.pem\"\nkey = \"site.key\"\n"
    ));
    (site, authority.pem().to_owned())
}

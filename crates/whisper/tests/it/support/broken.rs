//! A site with a theme, and commits of which no server can make an instance (specs/040-blue-green-swaps FR-010, SC-005,
//! SC-012).

use std::collections::BTreeMap;
use std::fs;

use testkit::packages::{Package, modules};

use crate::extensions::acme;
use crate::living::{Way, bring};
use crate::site_repository::Site;
use crate::themes::{ROUTES, THEME, answering, configuration, everything, shown, theme};

/// The files of a commit, each at its path.
pub type Files = BTreeMap<String, Vec<u8>>;

/// A commit that cannot be served.
pub struct Broken {
    /// What is wrong.
    pub name: &'static str,
    /// The step that fails.
    pub step: &'static str,
    /// What the reason, or a problem of a file, says.
    pub says: &'static str,
    /// Its files.
    pub files: Files,
}

/// A post of the site.
const POST: &str = "content/posts/p.md";

/// The site, which shows what it has through its theme.
pub fn site() -> Site {
    let site = shown(Some(THEME), &[(THEME, &answering())]);
    site.commit("main", &[(POST, post("ana").as_bytes())]);
    site
}

fn post(author: &str) -> String {
    format!(
        "---\ntitle: P\nauthor: {author}\nstatus: published\ndate: 2026-01-02T00:00:00Z\n---\nHi\n"
    )
}

/// The files of `package` where a site has the theme.
pub fn installed(package: &Package) -> Files {
    installed_as(THEME, package)
}

/// The files of `package` where a site has the extension `id`.
pub fn installed_as(id: &str, package: &Package) -> Files {
    let files = package.files().iter();
    files
        .map(|(path, bytes)| (format!("extensions/{id}/{path}"), bytes.clone()))
        .collect()
}

/// The theme, whose answer for the route at `number` cannot be used.
#[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
pub fn failing_at(number: usize) -> Package {
    let mut answers = ROUTES.map(everything);
    "{}".clone_into(answers.get_mut(number).unwrap());
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let theme = theme(&ROUTES, &modules::answering(&[], &answers));
    theme.signed(&acme()).unwrap()
}

/// The configuration of the site with another title.
pub fn titled(title: &str) -> Files {
    let text = configuration(Some(THEME));
    let text = text.replace("title = \"Pulled\"", &format!("title = \"{title}\""));
    one("site.toml", &text)
}

fn one(path: &str, text: &str) -> Files {
    Files::from([(path.to_owned(), text.as_bytes().to_vec())])
}

/// One for each step that can fail at any server.
pub fn all() -> Vec<Broken> {
    let mut forged = installed(&answering());
    let template = format!("extensions/{THEME}/templates/page.html");
    forged.insert(template, b"forged".to_vec());
    let mut content = titled("Content");
    content.extend(one(POST, &post("nobody")));
    let elsewhere = configuration(Some(THEME)).replace("= \"main\"", "= \"nowhere\"");
    vec![
        Broken {
            name: "a setting of the site",
            step: "configuration",
            says: "site.toml",
            files: one("site.toml", "schema = 1\n"),
        },
        Broken {
            name: "the branch of the environment",
            step: "repository",
            says: "nowhere",
            files: one("site.toml", &elsewhere),
        },
        Broken {
            name: "the seal of an extension",
            step: "extensions",
            says: "is refused, and was not before",
            files: forged,
        },
        Broken {
            name: "an item beside a changed setting",
            step: "content",
            says: "p.md",
            files: content,
        },
        Broken {
            name: "a page of the theme",
            step: "pages",
            says: "the front page, `/`, is not shown",
            files: installed(&failing_at(0)),
        },
    ]
}

impl Broken {
    /// The files of the commit that makes it good again in `site`, which has it not yet, and gives the site this `title`.
    #[expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]
    pub fn repaired(&self, site: &Site, title: &str) -> Files {
        let former = self.files.keys().map(|path| {
            let former = fs::read(site.origin.join(path)).unwrap();
            (path.clone(), former)
        });
        let mut files: Files = former.collect();
        files.extend(titled(title));
        files
    }
}

/// Commits `files` and brings them to the server of `site`.
pub fn brought(site: &Site, files: &Files) -> String {
    let files = files.iter();
    let files: Vec<(&str, &[u8])> = files
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    bring(site, Way::GitPull, &files)
}

//! The three sites the benchmarks read (research R8): made by rules and with fixed dates, so that
//! each prepared folder holds the same.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::GixRepositories;
use adapter_index::SiteIndex;
use adapter_markup::Markdown;
use application::configuration::load_site;
use application::content::{Formats, SiteRules};
use application::index::{CommitContent, IndexStore, Rebuilt, Updated, rebuild_index, update};
use application::repository::{SiteRepositories, SiteRepository};
use domain::configuration::{BranchName, SiteConfiguration};
use domain::policy::PolicySet;
use domain::repository::VerifiedRecord;
use testkit::git::Git;

use crate::{Discarded, policy, text};

/// How many items each site has, besides the plain site's three of [`SPECIAL`].
pub const ITEMS: usize = 500;

/// How many commits move the items of the full site, five each.
const MOVES: usize = 50;

/// How many redirects the full site declares.
pub const DECLARED: usize = 50;

/// The moment visitors look at the sites, after every item's date.
pub const MOMENT: &str = "2026-12-31T00:00:00Z";

/// The branch of the plain site with one commit more than `main`, which changes one post.
pub const NEXT: &str = "next";

/// The posts of the plain site that are rendered.
pub const SPECIAL: [&str; 3] = ["ordinary", "links", "html"];

/// A site in a prepared folder.
pub struct Site {
    folder: PathBuf,
}

impl Site {
    /// The site of posts with a few links.
    pub fn plain(folder: &Path) -> Self {
        Self {
            folder: folder.join("plain"),
        }
    }

    /// The site with terms, a declared type with fields, a history, and declared redirects.
    pub fn full(folder: &Path) -> Self {
        Self {
            folder: folder.join("full"),
        }
    }

    /// The plain site, in English and with a search, which the other two have turned off: so what is
    /// measured of them does not pay for it (specs/030-site-search SC-005).
    pub fn searched(folder: &Path) -> Self {
        Self {
            folder: folder.join("searched"),
        }
    }

    /// Its working copy.
    pub fn repository(&self) -> PathBuf {
        self.folder.join("repository")
    }

    /// Its configuration.
    pub fn configuration(&self) -> Result<SiteConfiguration, String> {
        load_site(&TomlFiles, &Discarded, &self.repository())
            .map(|(site, _)| site)
            .map_err(text)
    }

    /// Its index, built when it was prepared.
    pub fn index(&self) -> SiteIndex {
        SiteIndex::new(self.index_folder())
    }

    /// The folder of that. No process removes it while benchmarks run.
    fn index_folder(&self) -> PathBuf {
        let folder = self.folder.join("index");
        let number = fs::read_to_string(folder.join("present"));
        folder.join(number.unwrap_or_default())
    }

    /// A folder for an index that is built to be measured, empty.
    pub fn fresh_index(&self) -> Result<SiteIndex, String> {
        let folder = self.folder.join("rebuilt");
        if folder.exists() {
            fs::remove_dir_all(&folder).map_err(text)?;
        }
        Ok(SiteIndex::new(folder))
    }

    /// A copy of its index in a folder called `name`, to write into.
    pub fn copied_index(&self, name: &str) -> Result<SiteIndex, String> {
        let folder = self.folder.join(name);
        if folder.exists() {
            fs::remove_dir_all(&folder).map_err(text)?;
        }
        fs::create_dir_all(&folder).map_err(text)?;
        for file in fs::read_dir(self.index_folder()).map_err(text)? {
            let file = file.map_err(text)?;
            fs::copy(file.path(), folder.join(file.file_name())).map_err(text)?;
        }
        Ok(SiteIndex::new(folder))
    }

    /// Builds `index` from its commit, as `whisper rebuild-index` does.
    pub fn rebuild(
        &self,
        configuration: &SiteConfiguration,
        policy: &PolicySet,
        index: &SiteIndex,
    ) -> Result<Rebuilt, String> {
        let repository = GixRepositories::default()
            .open(&self.repository())
            .map_err(text)?
            .ok_or("the site has no repository")?;
        let formats = Formats {
            front_matter: &DocumentFrontMatter,
            markup: &Markdown,
        };
        let rules = SiteRules::of(configuration);
        let policy = Some(policy);
        rebuild_index(
            &repository,
            &TomlFiles,
            formats,
            index,
            &Discarded,
            rules,
            policy,
        )
        .map_err(text)
    }

    /// Updates `index` from what it has to the last commit of `branch`, as a server does that sees one.
    pub fn update(
        &self,
        configuration: &SiteConfiguration,
        policy: &PolicySet,
        (index, branch): (&SiteIndex, &str),
    ) -> Result<Updated, String> {
        let repository = GixRepositories::default()
            .open(&self.repository())
            .map_err(text)?
            .ok_or("the site has no repository")?;
        let branch = BranchName::new(branch).map_err(text)?;
        let commit =
            { repository.head(&branch).map_err(text)? }.ok_or("there is no such branch")?;
        let formats = Formats {
            front_matter: &DocumentFrontMatter,
            markup: &Markdown,
        };
        update(
            &CommitContent::new(&repository, commit),
            &TomlFiles,
            formats,
            (index, &index.open().map_err(text)?),
            &Discarded,
            SiteRules::of(configuration),
            Some(policy),
        )
        .map_err(text)
    }

    /// Makes the site from `stream`, a `git fast-import` stream that writes `main`, and its index.
    fn make(&self, stream: &str) -> Result<(), String> {
        fs::create_dir_all(&self.folder).map_err(text)?;
        let git = Git::new(&self.folder)?;
        let repository = self.repository();
        git.init(&repository, "main")?;
        let mut import = git
            .command(&repository)
            .args(["fast-import", "--quiet"])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(text)?;
        if let Some(mut input) = import.stdin.take() {
            input.write_all(stream.as_bytes()).map_err(text)?;
        }
        let status = import.wait().map_err(text)?;
        if !status.success() {
            return Err(format!("`git fast-import` failed: {status}"));
        }
        git.run(&repository, &["reset", "--quiet", "--hard"])?;
        let opened = GixRepositories::default()
            .open(&repository)
            .map_err(text)?
            .ok_or("the site has no repository")?;
        let commit = git.head(&repository, "main")?;
        let main = BranchName::new("main").map_err(text)?;
        opened
            .record_verified(&VerifiedRecord::default().with(main, commit))
            .map_err(text)?;
        self.rebuild(&self.configuration()?, &policy::policy()?, &self.index())
            .map(drop)
    }
}

/// One of the sites.
#[derive(Clone, Copy)]
pub enum Which {
    /// [`Site::plain`].
    Plain,
    /// [`Site::full`].
    Full,
    /// [`Site::searched`].
    Searched,
}

impl Which {
    /// Makes the site and its index in `folder`.
    pub fn prepare(self, folder: &Path) -> Result<(), String> {
        match self {
            Self::Plain => Site::plain(folder).make(&plain(&settings(OFF))),
            Self::Full => Site::full(folder).make(&full()),
            Self::Searched => Site::searched(folder).make(&plain(&searched())),
        }
    }
}

/// The start of a commit of a stream, the `number`th, some seconds after the one before.
fn commit(number: usize) -> String {
    // After every item's date.
    let time = 1_798_700_000 + number;
    format!("commit refs/heads/main\ncommitter F <f@example.com> {time} +0000\ndata 1\nc\n")
}

/// A file of a commit of a stream.
fn file(path: &str, content: &str) -> String {
    format!(
        "M 100644 inline {path}\ndata {}\n{content}\n",
        content.len()
    )
}

/// What turns the search of a site off.
const OFF: &str = "\n[search]\nenabled = false\n";

/// The settings of a site in English with a search.
fn searched() -> String {
    file(
        "site.toml",
        &SETTINGS.replace("[site]\n", "[site]\nlanguage = \"en\"\n"),
    )
}

/// The settings of a site that says no more.
const SETTINGS: &str = "schema = 1\n\n[site]\ntitle = \"Measured\"\n\
                        base_address = \"http://localhost:8080/\"\n\n\
                        [environments]\nproduction = \"main\"\n";

/// The settings of a site, with `more`.
fn settings(more: &str) -> String {
    file("site.toml", &format!("{SETTINGS}{more}"))
}

/// The front matter of a dated item, number `index`, with `more` fields.
fn dated(index: usize, more: &str) -> String {
    format!(
        "+++\ntitle = \"Item {index}\"\nauthor = \"ana\"\nstatus = \"published\"\n\
         date = 2026-{:02}-{:02}T09:30:00Z\n{more}+++\n",
        1 + index % 12,
        1 + index % 28
    )
}

/// `count` sections of text with some of everything a post may hold, a link to another post of
/// the plain site in every `linked`th, or in none with 0.
fn sections(count: usize, linked: usize, index: usize) -> String {
    let mut text = String::new();
    for part in 0..count {
        let _ = write!(
            text,
            "## Part {part}\n\nSome *words* of **this** part, with `code` & more of them, so that \
             the paragraph is as long as most.\n\n- one thing\n- and another\n\n"
        );
        if linked > 0 && part % linked == 0 {
            let to = (index * 7 + part * 49) % ITEMS;
            let _ = write!(
                text,
                "See [another post](../{}/p{to}.md#part-0).\n\n",
                to % 10
            );
        }
    }
    text
}

/// The stream of the plain site with `settings`.
fn plain(settings: &str) -> String {
    let special = [
        // A post of some pages, with a link now and then.
        sections(20, 10, 1),
        // A link in every section.
        sections(60, 1, 2),
        // HTML that is permitted, in blocks and within lines, and a table.
        "<details><summary>More</summary><p>Some <kbd>Ctrl</kbd> and <abbr title=\"Two\">2</abbr> \
         and <mark>this</mark>.</p></details>\n\nText with <sub>low</sub> and <sup>high</sup>.\n\n\
         | A | B |\n| - | - |\n| 1 | <b>2</b> |\n\n"
            .repeat(40),
    ];
    let mut stream = commit(0) + settings;
    for index in 0..ITEMS {
        let text = dated(index, "") + &sections(12, 4, index);
        stream += &file(&format!("content/posts/{}/p{index}.md", index % 10), &text);
    }
    for (name, body) in SPECIAL.iter().zip(special) {
        let path = format!("content/posts/special/{name}.md");
        stream += &file(&path, &(dated(0, "") + &body));
    }
    // What an update is measured with: one other post, on a branch that nothing else looks at.
    stream += &commit(1).replace("heads/main", &format!("heads/{NEXT}"));
    stream += "from refs/heads/main\n";
    let changed = dated(1, "") + &sections(12, 4, 2);
    stream + &file("content/posts/1/p1.md", &changed)
}

/// What the full site declares besides its redirects.
const DECLARATIONS: &str = "\n[types.recipes]\nname = \"Recipes\"\n\n\
    [fields.recipes.rank]\ntype = \"integer\"\nqueryable = true\n\n\
    [fields.recipes.subtitle]\ntype = \"text\"\n\n\
    [fields.recipes.labels]\ntype = \"text\"\nlist = true\nqueryable = true\n";

/// Item `index` of the full site, its path and text: in turn a post with terms, and a recipe with
/// fields. Once `moved`, it has another slug.
fn item(index: usize, moved: bool) -> (String, String) {
    let slug = if moved {
        format!("slug = \"new-{index}\"\n")
    } else {
        String::new()
    };
    let (path, more) = if index.is_multiple_of(2) {
        let terms = format!(
            "categories = [\"c{}/d{}\"]\ntags = [\"t{}\", \"u{}\"]\n",
            index % 5,
            index % 3,
            index % 25,
            index % 40
        );
        (format!("posts/{}/p{index}", index % 10), terms)
    } else {
        let fields = format!(
            "[fields]\nrank = {}\nsubtitle = \"Subtitle {index}\"\nlabels = [\"l{}\", \"m{}\"]\n",
            index % 100,
            index % 20,
            index % 7
        );
        (format!("recipes/{}/r{index}", index % 10), fields)
    };
    let text = dated(index, &(slug + &more)) + &sections(6, 0, index);
    (format!("content/{path}.md"), text)
}

/// The categories the full site defines: five, each with three below it.
fn categories() -> String {
    let mut defined = String::new();
    for at in 0..5 {
        let _ = write!(defined, "[[terms]]\npath = \"c{at}\"\nname = \"C{at}\"\n\n");
        for below in 0..3 {
            let path = format!("c{at}/d{below}");
            let _ = write!(
                defined,
                "[[terms]]\npath = \"{path}\"\nname = \"D{below}\"\n\n"
            );
        }
    }
    defined
}

/// The stream of the full site: its items, then [`MOVES`] commits that give the first [`MOVED`]
/// another slug, the last of which declares its redirects.
fn full() -> String {
    let mut stream = commit(0) + &settings(&format!("{DECLARATIONS}{OFF}"));
    stream += &file("content/taxonomies/categories.toml", &categories());
    for index in 0..ITEMS {
        let (path, text) = item(index, false);
        stream += &file(&path, &text);
    }
    for number in 0..MOVES {
        stream += &commit(1 + number);
        for at in 0..5 {
            let (path, text) = item(number * 5 + at, true);
            stream += &file(&path, &text);
        }
        if number + 1 == MOVES {
            let redirects = (0..DECLARED).fold(String::new(), |text, at| {
                text + &format!("\n[[redirects]]\nfrom = \"/old/{at}/\"\nto = \"/recipes/\"\n")
            });
            stream += &settings(&format!("{DECLARATIONS}{OFF}{redirects}"));
        }
    }
    stream
}

/// How many items of the full site have moved: the first ones.
pub const MOVED: usize = MOVES * 5;

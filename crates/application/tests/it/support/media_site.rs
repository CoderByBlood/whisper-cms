//! Sites whose content names media, for the tests of its check.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use application::configuration::{Position, ReadError};
use application::content::{
    CheckedContent, ContentEntry, ContentFiles, Formats, FrontMatterFormat, SiteRules,
    check_changed, split,
};
use application::markup::{
    ContentMarkup, Excess, FoundPicture, MarkupReport, MarkupRules, Rendered, Source,
};
use application::media::PictureReader;
use application::repository::Beginning;
use domain::content::{ContentId, ContentItem};
use domain::media::{Library, PictureSize};
use testkit::fakes::{FakeContentFiles, FakeFrontMatter, FakeMarkup, FakeMetrics};

use crate::history::{SITE, document, settings};
use crate::support::abs;

/// A content file whose front matter begins with `fields`, five lines before its body, if `fields` is one.
pub fn front(fields: &str, body: &str) -> String {
    let (before, after) = if fields.starts_with('[') {
        ("", fields)
    } else {
        (fields, "")
    };
    let before = if before.is_empty() {
        String::new()
    } else {
        format!("{before}\n")
    };
    let after = if after.is_empty() {
        String::new()
    } else {
        format!("{after}\n")
    };
    format!("+++\n{before}title = \"T\"\nauthor = \"ana\"\nstatus = \"draft\"\n{after}+++\n{body}")
}

/// Content files that note which folders are listed.
pub struct Noted {
    files: FakeContentFiles,
    listed: RefCell<Vec<PathBuf>>,
}

impl ContentFiles for Noted {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        self.listed.borrow_mut().push(root.to_owned());
        self.files.entries(root)
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.files.read(path, limit)
    }

    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError> {
        self.files.beginning(path, most)
    }
}

/// A markup that finds one decorative picture alone in a link in every body.
struct Alone;

impl PictureReader for Alone {
    fn size(&self, beginning: &[u8]) -> Option<PictureSize> {
        FakeMarkup.size(beginning)
    }
}

impl ContentMarkup for Alone {
    fn inspect(&self, _: &str, _: MarkupRules<'_>) -> MarkupReport {
        let picture = FoundPicture {
            written: "https://example.com/a.jpg".to_owned(),
            alt: Some(String::new()),
            is_alone: true,
            position: Position::new(3, 5),
        };
        MarkupReport {
            pictures: vec![picture],
            ..MarkupReport::default()
        }
    }

    fn render(
        &self,
        body: &str,
        rules: MarkupRules<'_>,
        source: impl Source,
    ) -> Result<Rendered, Excess> {
        FakeMarkup.render(body, rules, source)
    }
}

/// A site in a folder.
pub struct Site {
    files: Noted,
    front_matter: FakeFrontMatter,
    sources: Vec<String>,
}

impl Site {
    /// The site with `files`, each a path and a text.
    pub fn new(files: &[(&str, &str)]) -> Self {
        let front_matter = FakeFrontMatter::default();
        let all = files
            .iter()
            .fold(FakeContentFiles::default(), |all, (path, text)| {
                if let Ok(parts) = split(text.as_bytes()) {
                    let root = document(parts.front_matter).unwrap();
                    front_matter.register(parts.format, parts.front_matter, root);
                }
                if path.starts_with("content/taxonomies/") {
                    let root = document(text).unwrap();
                    front_matter.register(FrontMatterFormat::Toml, text, root);
                }
                all.with_file(&Path::new(abs("/site")).join(path), *text)
            });
        Self::of(all, front_matter)
    }

    const fn of(files: FakeContentFiles, front_matter: FakeFrontMatter) -> Self {
        let listed = RefCell::new(Vec::new());
        Self {
            files: Noted { files, listed },
            front_matter,
            sources: Vec::new(),
        }
    }

    /// The same with the files `media` in its folder.
    pub fn with(self, media: &[&str]) -> Self {
        let top = Path::new(abs("/site/media"));
        let files = { media.iter() }.fold(self.files.files, |files, path| {
            files.with_file(&top.join(path), "a medium")
        });
        Self::of(files, self.front_matter)
    }

    /// The same whose `site.toml` names the libraries `sources`.
    pub fn naming(mut self, sources: &[&str]) -> Self {
        self.sources = sources.iter().map(|one| (*one).to_owned()).collect();
        self
    }

    /// The same with a link `name` in its folder.
    pub fn with_link(self, name: &str) -> Self {
        let link = Path::new(abs("/site/media")).join(name);
        Self::of(self.files.files.with_link(&link), self.front_matter)
    }

    /// Its files.
    pub const fn files(&self) -> &Noted {
        &self.files
    }

    /// How often the folder `path` was listed.
    pub fn listed(&self, path: &Path) -> usize {
        let listed = self.files.listed.borrow();
        listed.iter().filter(|one| *one == path).count()
    }

    /// Whether a file below `path` was read.
    pub fn read_below(&self, path: &Path) -> bool {
        self.files
            .files
            .reads()
            .iter()
            .any(|one| one.starts_with(path))
    }

    /// What the check finds.
    pub fn check(&self) -> CheckedContent {
        self.checked(&FakeMarkup, &BTreeMap::new())
    }

    /// What the check finds that does not read the files of the `known` items.
    pub fn check_knowing(&self, known: &BTreeMap<ContentId, ContentItem>) -> CheckedContent {
        self.checked(&FakeMarkup, known)
    }

    /// The files below `content/` that were read, in the order of their paths.
    pub fn contents_read(&self) -> BTreeSet<String> {
        let reads = self.files.files.reads();
        let below = reads
            .iter()
            .filter_map(|one| one.strip_prefix(abs("/site/content")).ok());
        below
            .map(|one| one.display().to_string().replace('\\', "/"))
            .collect()
    }

    /// The same, with a decorative picture alone in a link in each body.
    pub fn check_with_a_picture_alone(&self) -> CheckedContent {
        self.checked(&Alone, &BTreeMap::new())
    }

    fn checked(
        &self,
        markup: &(impl ContentMarkup + PictureReader),
        known: &BTreeMap<ContentId, ContentItem>,
    ) -> CheckedContent {
        let fields =
            "[types.recipes]\nname = \"Recipes\"\n[fields.recipes.photo]\ntype = \"media\"\n";
        let sources = { self.sources.iter() }
            .map(|one| format!("[library.{one}]\nplugin = \"acme/photocloud\"\n"));
        let site = settings(&format!("{SITE}{fields}{}", sources.collect::<String>()));
        let library = Library::new(site.library(), &BTreeMap::new());
        let formats = Formats {
            front_matter: &self.front_matter,
            markup,
        };
        let top = Path::new(abs("/site"));
        check_changed(
            &self.files,
            formats,
            &FakeMetrics::default(),
            top,
            SiteRules::of(&site).with_library(&library),
            None,
            known,
        )
    }
}

/// Every problem of `content` as `file:line code message | help`, and then every notice.
pub fn told(content: &CheckedContent) -> Vec<String> {
    let name = |path: &Path| {
        let path = path.strip_prefix(abs("/site/content")).unwrap();
        path.display().to_string().replace('\\', "/")
    };
    let problems = { content.invalid.iter() }
        .flat_map(|invalid| &invalid.files)
        .flat_map(|(_, problems)| problems.iter())
        .map(|one| {
            let line = one.position.unwrap().line;
            let help = one.help.as_deref().unwrap();
            format!(
                "{}:{line} {} {} | {help}",
                name(&one.file),
                one.code.as_str(),
                one.message
            )
        });
    let notices = { content.notices.iter() }
        .map(|one| format!("notice {} {} {}", name(&one.file), one.code, one.message));
    problems.chain(notices).collect()
}

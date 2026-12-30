//! Sites with a history: commits written as text, read through the fakes, and the index built
//! from them.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use application::configuration::{Key, Node, Position, SourceFile, Value, validate_site};
use application::content::{FrontMatterFormat, SiteRules, split};
use application::index::{
    CommitContent, ContentIndex, FormerAddresses, IndexBuild, IndexStore as _, RebuildError,
    Rebuilt, Updated, former_addresses, index_commit, rebuild_index, update,
};
use application::repository::{GitError, SiteRepositories, SiteRepository};
use domain::address::Target;
use domain::configuration::{BranchName, RepositorySource, SiteConfiguration};
use domain::content::ContentKind;
use domain::feed::FeedOf;
use domain::media::Library;
use domain::repository::{CommitId, VerifiedRecord};
use testkit::fakes::{
    FakeCommit, FakeConfigurationFiles, FakeCredentials, FakeFrontMatter, FakeIndexStore,
    FakeMetrics, FakeRemote, FakeRepositories, FakeRepository,
};

/// The start of 2026, in seconds since the start of 1970.
pub const START: i64 = 1_767_225_600;

/// The settings every site here starts from.
pub const SITE: &str = "schema = 1
[site]
title = \"Example\"
base_address = \"https://example.com/\"
time_zone = \"UTC\"
[environments]
production = \"main\"
";

fn node(value: Value) -> Node {
    Node {
        position: Position::new(1, 1),
        value,
    }
}

/// The table of `table` at `path`, made when it is missing: the last one of a list of tables.
fn open<'a>(table: &'a mut Vec<(Key, Node)>, path: &[&str]) -> Option<&'a mut Vec<(Key, Node)>> {
    let Some((first, rest)) = path.split_first() else {
        return Some(table);
    };
    if !table.iter().any(|(key, _)| key.name == *first) {
        let key = Key {
            name: (*first).to_owned(),
            position: Position::new(1, 1),
        };
        table.push((key, node(Value::Table(Vec::new()))));
    }
    let (_, found) = table.iter_mut().find(|(key, _)| key.name == *first)?;
    let inner = match &mut found.value {
        Value::Table(inner) => Some(inner),
        Value::Array(items) => match &mut items.last_mut()?.value {
            Value::Table(inner) => Some(inner),
            _ => None,
        },
        _ => None,
    };
    open(inner?, rest)
}

fn value(text: &str) -> Option<Value> {
    if let Some(inner) = text.strip_prefix("{ ") {
        let entries = inner.strip_suffix(" }")?.split(", ");
        let entries = entries.map(|entry| {
            let (name, written) = entry.split_once(" = ")?;
            let key = Key {
                name: name.to_owned(),
                position: Position::new(1, 1),
            };
            Some((key, node(value(written)?)))
        });
        entries.collect::<Option<_>>().map(Value::Table)
    } else if let Some(inner) = text.strip_prefix("[{ ") {
        let tables = inner.strip_suffix(" }]")?.split(" }, { ");
        let tables = tables.map(|table| value(&format!("{{ {table} }}")).map(node));
        tables.collect::<Option<_>>().map(Value::Array)
    } else if let Some(inner) = text.strip_prefix('[') {
        let inner = inner.strip_suffix(']')?;
        let items = inner.split(", ").filter(|item| !item.is_empty());
        items
            .map(|item| value(item).map(node))
            .collect::<Option<_>>()
            .map(Value::Array)
    } else if let Some(inner) = text.strip_prefix('"') {
        inner
            .strip_suffix('"')
            .map(|text| Value::String(text.to_owned()))
    } else if ["true", "false"].contains(&text) {
        Some(Value::Boolean(text == "true"))
    } else if let Ok(number) = text.parse() {
        Some(Value::Integer(number))
    } else {
        text.starts_with(|c: char| c.is_ascii_digit())
            .then(|| Value::DateTime(text.to_owned()))
    }
}

/// The document `text` holds, in the part of TOML these tests use: headers of tables and of lists
/// of tables, and keys with a text, number, flag, date, list, or table on one line. `None` for anything
/// else.
pub fn document(text: &str) -> Option<Node> {
    let mut root = Vec::new();
    let mut at: Vec<&str> = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        if let Some(name) = line
            .strip_prefix("[[")
            .and_then(|line| line.strip_suffix("]]"))
        {
            at = vec![name];
            if !root.iter().any(|(key, _): &(Key, Node)| key.name == name) {
                let key = Key {
                    name: name.to_owned(),
                    position: Position::new(1, 1),
                };
                root.push((key, node(Value::Array(Vec::new()))));
            }
            let (_, list) = root.iter_mut().find(|(key, _)| key.name == name)?;
            let Value::Array(items) = &mut list.value else {
                return None;
            };
            items.push(node(Value::Table(Vec::new())));
        } else if let Some(path) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            at = path.split('.').collect();
            open(&mut root, &at)?;
        } else {
            let (name, written) = line.split_once(" = ")?;
            let key = Key {
                name: name.to_owned(),
                position: Position::new(1, 1),
            };
            let value = node(value(written)?);
            open(&mut root, &at)?.push((key, value));
        }
    }
    Some(node(Value::Table(root)))
}

/// The site configuration `text` describes.
pub fn settings(text: &str) -> SiteConfiguration {
    validate_site(&SourceFile {
        path: PathBuf::from("site.toml"),
        root: document(text).unwrap(),
    })
    .unwrap()
}

/// A published content file: `fields`, a line each, and `body`.
pub fn published(fields: &str, body: &str) -> String {
    format!("+++\ntitle = \"T\"\nauthor = \"ana\"\nstatus = \"published\"\n{fields}\n+++\n{body}")
}

/// A post published on 2 January 2025, with `slug`.
pub fn post(slug: &str, body: &str) -> String {
    published(
        &format!("slug = \"{slug}\"\ndate = 2025-01-02T00:00:00Z"),
        body,
    )
}

/// A site whose commits are made one by one on `main`.
pub struct History {
    repositories: FakeRepositories,
    source: RepositorySource,
    pub front_matter: FakeFrontMatter,
    pub configurations: FakeConfigurationFiles,
    commits: RefCell<Vec<CommitId>>,
}

fn main() -> BranchName {
    BranchName::new("main").unwrap()
}

impl History {
    /// A site without a commit.
    pub fn new() -> Self {
        Self {
            repositories: FakeRepositories::default(),
            source: RepositorySource::Local(PathBuf::from("/source")),
            front_matter: FakeFrontMatter::default(),
            configurations: FakeConfigurationFiles::default(),
            commits: RefCell::default(),
        }
    }

    /// A site with each of `commits`, made a day after the one before it, the first on the first
    /// day of 2026.
    pub fn of(commits: &[&[(&str, &str)]]) -> Self {
        let history = Self::new();
        for (day, files) in (0..).zip(commits) {
            history.day(day, files);
        }
        history
    }

    /// Makes the documents of `text`, the file `path`, known to the fakes.
    fn register(&self, path: &str, text: &str) {
        if path == "site.toml" {
            if let Some(root) = document(text) {
                self.configurations.register(text, root);
            }
        } else if let Ok(parts) = split(text.as_bytes()) {
            if let Some(root) = document(parts.front_matter) {
                self.front_matter
                    .register(parts.format, parts.front_matter, root);
            }
        } else if let Some(root) = document(text) {
            self.front_matter
                .register(FrontMatterFormat::Toml, text, root);
        }
    }

    /// `files` as a commit of `seconds`; an empty text removes its file.
    pub fn changes(&self, seconds: i64, files: &[(&str, &str)]) -> FakeCommit {
        files
            .iter()
            .fold(FakeCommit::default().at(seconds), |commit, (path, text)| {
                if text.is_empty() {
                    commit.without(path)
                } else {
                    self.register(path, text);
                    commit.file(path, text)
                }
            })
    }

    /// Commits `files` at the start of the day `day` days after the start of 2026.
    pub fn day(&self, day: i64, files: &[(&str, &str)]) {
        self.push(self.changes(START + day * 86_400, files));
    }

    /// Makes `commit` the next one of `main`.
    pub fn push(&self, commit: FakeCommit) {
        let id = self.remote().push(&main(), commit);
        self.commits.borrow_mut().push(id);
    }

    /// The remote, for making other branches.
    pub fn remote(&self) -> FakeRemote {
        self.repositories.remote(&self.source)
    }

    /// The fakes' repositories, for making them fail.
    pub const fn repositories(&self) -> &FakeRepositories {
        &self.repositories
    }

    /// The commits made on `main`, in order.
    pub fn commits(&self) -> Vec<CommitId> {
        self.commits.borrow().clone()
    }

    /// A clone of the site, at its last commit, which is verified.
    pub fn cloned(&self) -> FakeRepository {
        let tip = self.commits().last().unwrap().clone();
        let path = format!("/sites/{}", self.commits().len());
        let clone = self.repositories.repository(Path::new(&path));
        if clone.checked_out().is_ok() {
            return clone;
        }
        let credentials = FakeCredentials::default();
        let clone = self
            .repositories
            .clone_from(&self.source, Path::new(&path), &tip, &credentials)
            .unwrap();
        clone
            .record_verified(&VerifiedRecord::default().with(main(), tip))
            .unwrap();
        clone
    }

    /// The former addresses at the last commit.
    pub fn former(&self) -> Result<FormerAddresses, GitError> {
        let tip = self.commits().last().unwrap().clone();
        former_addresses(
            &self.cloned(),
            &self.configurations,
            &self.front_matter,
            &tip,
        )
    }

    /// Each former address and what had it, as `/about/: page about until 2`, where 2 is the third
    /// commit.
    pub fn found(&self) -> Vec<String> {
        let commits = self.commits();
        let found = self.former().unwrap().addresses.into_iter();
        found
            .map(|(address, holders)| {
                let holders: Vec<String> = holders
                    .iter()
                    .map(|holder| {
                        let until = commits.iter().position(|id| *id == holder.since).unwrap();
                        format!("{} until {until}", target(&holder.target))
                    })
                    .collect();
                format!("{address}: {}", holders.join(", "))
            })
            .collect()
    }

    /// Those of [`Self::found`] that are items', by address.
    pub fn items(&self) -> Vec<String> {
        let mut found = self.found();
        found.retain(|line| line.contains(": post ") || line.contains(": page "));
        found
    }

    /// The index of the last commit, whose `site.toml` is `site`.
    pub fn index(&self, site: &str) -> (FakeIndexStore, Rebuilt) {
        let store = FakeIndexStore::default();
        let rebuilt = self.rebuild(site, &store).unwrap();
        (store, rebuilt)
    }

    /// The index of `clone`'s commit `commit`, whose `site.toml` is `site`, whatever is checked out.
    pub fn index_commit(&self, clone: &FakeRepository, commit: &CommitId, site: &str) -> Rebuilt {
        let settings = settings(site);
        let library = Library::new(settings.library(), &BTreeMap::new());
        index_commit(
            &CommitContent::new(clone, commit.clone()),
            &self.configurations,
            application::content::Formats {
                front_matter: &self.front_matter,
                markup: &testkit::fakes::FakeMarkup,
            },
            &FakeIndexStore::default(),
            &FakeMetrics::default(),
            SiteRules::of(&settings).with_library(&library),
            None,
        )
        .unwrap()
    }

    /// Updates `store` from the `served` index of an earlier commit to the last one, whose `site.toml` is `site`.
    pub fn update(
        &self,
        site: &str,
        (store, served): (&FakeIndexStore, &impl ContentIndex),
    ) -> Result<Updated, RebuildError> {
        let clone = self.cloned();
        let tip = self.commits().last().unwrap().clone();
        self.repositories.forget_calls();
        self.update_from(&clone, &tip, site, (store, served))
    }

    /// The same from the commit `tip` of `clone`.
    pub fn update_from(
        &self,
        clone: &FakeRepository,
        tip: &CommitId,
        site: &str,
        stores: (&FakeIndexStore, &impl ContentIndex),
    ) -> Result<Updated, RebuildError> {
        let settings = settings(site);
        let library = Library::new(settings.library(), &BTreeMap::new());
        update(
            &CommitContent::new(clone, tip.clone()),
            &self.configurations,
            application::content::Formats {
                front_matter: &self.front_matter,
                markup: &testkit::fakes::FakeMarkup,
            },
            stores,
            &FakeMetrics::default(),
            SiteRules::of(&settings).with_library(&library),
            None,
        )
    }

    /// Rebuilds `store` from the last commit, whose `site.toml` is `site`.
    pub fn rebuild(&self, site: &str, store: &FakeIndexStore) -> Result<Rebuilt, RebuildError> {
        let settings = settings(site);
        let library = Library::new(settings.library(), &BTreeMap::new());
        rebuild_index(
            &self.cloned(),
            &self.configurations,
            application::content::Formats {
                front_matter: &self.front_matter,
                markup: &testkit::fakes::FakeMarkup,
            },
            store,
            &FakeMetrics::default(),
            SiteRules::of(&settings).with_library(&library),
            None,
        )
    }
}

fn kind(kind: ContentKind) -> String {
    match kind {
        ContentKind::Post => "post".to_owned(),
        ContentKind::Page => "page".to_owned(),
        ContentKind::Custom(_) => kind.folder().to_string(),
    }
}

/// `target` in words.
pub fn target(target: &Target) -> String {
    match target {
        Target::Item(id) => format!("{} {}", kind(id.kind()), id.path().as_str()),
        Target::Term(id) => format!("term {} {}", id.taxonomy().as_str(), id.path().as_str()),
        Target::Listing(kind) => format!("listing {}", kind.folder()),
        Target::Feed(feed) => {
            let of = match &feed.of {
                FeedOf::Posts => "posts".to_owned(),
                FeedOf::Type(slug) => slug.to_string(),
                FeedOf::Term(id) => format!("{} {}", id.taxonomy().as_str(), id.path().as_str()),
                FeedOf::Author(name) => format!("author {}", name.as_str()),
            };
            format!("feed {} {of}", feed.format)
        }
        other => format!("{other:?}"),
    }
}

/// The index of `store` as another WhisperCMS would have built it, without its items.
pub fn of_another_program(store: &FakeIndexStore) -> FakeIndexStore {
    let build = store.open().unwrap().build().clone();
    let build = IndexBuild {
        program: "0.0.1".to_owned(),
        ..build
    };
    FakeIndexStore::default().with_index(build, &[])
}

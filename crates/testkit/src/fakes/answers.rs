//! The fake of `Answers`: a site that answers as a test says.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use application::discovery::StoredFile;
use application::extensions::{NoReading, Reading, RequestFacts};
use application::index::IndexError;
use application::proposals::BeforePage;
use application::serving::{
    Answer, AnswerError, Answers, Finding, FoundItem, MediaFile, Place, TextFile,
};
use application::themes::SitePage;
use domain::address::{Address, PageNumber, Paged, Target};
use domain::configuration::BaseAddress;
use domain::content::ContentId;
use domain::discovery::SitemapFile;
use domain::feed::FeedFormat;
use domain::media::MediaType;
use domain::policy::ExtensionId;
use domain::proposal::{
    Detour, MenuProposal, Proposal, ProposalRefusal, ProposalRules, WidgetProposal,
};
use domain::repository::CommitId;
use jiff::Timestamp;

use super::site_files::file;
use super::sitemap_store::stored_file;

/// What a request at one path gets.
#[derive(Clone, Debug)]
enum Scripted {
    Answer(Answer),
    Fail,
    Panic,
    Wait(Gate),
}

/// Holds back the answers, or the requests to finalize, that wait for it until it is opened.
#[derive(Clone, Debug, Default)]
pub struct Gate(Arc<(Mutex<(usize, bool)>, Condvar)>);

impl Gate {
    fn state(&self) -> MutexGuard<'_, (usize, bool)> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets every answer go, those asked for later too.
    pub fn open(&self) {
        self.state().1 = true;
        self.0.1.notify_all();
    }

    /// Returns once `count` requests have reached the gate.
    pub fn reached(&self, count: usize) {
        let waited = self
            .0
            .1
            .wait_while(self.state(), |(reached, _)| *reached < count);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    /// How many requests have reached the gate so far.
    #[must_use]
    pub fn count(&self) -> usize {
        self.state().0
    }

    /// Waits here until the gate is open.
    pub(super) fn pass(&self) {
        let mut state = self.state();
        state.0 += 1;
        self.0.1.notify_all();
        let waited = self.0.1.wait_while(state, |(_, open)| !*open);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }
}

/// Gives the answer set for each path, [`Answer::NotFound`] for any other, and remembers what it
/// was asked. Where a page is set, a detour is followed: with a status, the page is `missing`. The labels of
/// entries that plugins add to its menus are at its end.
#[derive(Debug, Default)]
pub struct FakeAnswers {
    scripts: BTreeMap<String, Scripted>,
    items: BTreeMap<String, FoundItem>,
    /// Where the search page is.
    searches: BTreeSet<String>,
    /// Where the feeds are.
    feeds: BTreeSet<String>,
    /// Each file, and the bytes that reading it gives.
    files: Vec<(MediaFile, Vec<u8>)>,
    /// The files of the sitemap, and the text of each.
    sitemap: Vec<(SitemapFile, String)>,
    /// The files of the sitemap that cannot be opened.
    unreadable: Vec<SitemapFile>,
    /// What is answered at a path only when it is asked for the first time.
    formers: Vec<(String, Answer)>,
    asked: Mutex<Vec<(String, Option<String>, Timestamp)>>,
    commit: ServedCommit,
}

/// The commit that all answers are of.
#[derive(Debug)]
struct ServedCommit(CommitId);

impl Default for ServedCommit {
    fn default() -> Self {
        Self(served_commit())
    }
}

/// The commit that fakes serve.
#[must_use]
pub fn served_commit() -> CommitId {
    CommitId::from_bytes([0xab; 20])
}

impl FakeAnswers {
    fn script(mut self, path: &str, scripted: Scripted) -> Self {
        self.scripts.insert(path.to_owned(), scripted);
        self
    }

    /// The same answers with `answer` at `path`.
    #[must_use]
    pub fn with(self, path: &str, answer: Answer) -> Self {
        self.script(path, Scripted::Answer(answer))
    }

    /// The same answers with `item` found at `path`.
    #[must_use]
    pub fn finding(mut self, path: &str, item: FoundItem) -> Self {
        self.items.insert(path.to_owned(), item);
        self
    }

    /// The same answers with `answer` for the search page, which is at `path`.
    #[must_use]
    pub fn searching(mut self, path: &str, answer: Answer) -> Self {
        self.searches.insert(path.to_owned());
        self.with(path, answer)
    }

    /// The same answers with an RSS feed found at `path`, whatever is answered there.
    #[must_use]
    pub fn feeding(mut self, path: &str) -> Self {
        self.feeds.insert(path.to_owned());
        self
    }

    /// The same answers with a file of `bytes` at `path`.
    #[must_use]
    pub fn with_file(self, path: &str, bytes: &[u8], media_type: MediaType) -> Self {
        self.with_cut_file(path, bytes, bytes.len(), media_type)
    }

    /// The same answers with a file of `bytes` at `path`, of which only the first `left` are there
    /// when it is read.
    #[must_use]
    pub fn with_cut_file(
        mut self,
        path: &str,
        bytes: &[u8],
        left: usize,
        media_type: MediaType,
    ) -> Self {
        let file = file(bytes);
        let there = bytes.iter().take(left).copied().collect();
        self.files.push((file.clone(), there));
        let answer = Answer::Media {
            file,
            media_type,
            lasting: false,
        };
        self.with(path, answer)
    }

    /// The same answers with the `file` of the sitemap at `path`, whose text is `text`, or without it is gone
    /// when it is opened.
    #[must_use]
    pub fn with_sitemap(mut self, path: &str, file: SitemapFile, text: Option<&str>) -> Self {
        let stored = stored_file(text.unwrap_or("gone"));
        let there = text.map(|text| (file.clone(), text.to_owned()));
        self.sitemap.extend(there);
        self.with(path, Answer::Text(TextFile::Sitemap { file, stored }))
    }

    /// The same answers, but for `former` when `path` is asked for the first time.
    #[must_use]
    pub fn after(mut self, path: &str, former: Answer) -> Self {
        self.formers.push((path.to_owned(), former));
        self
    }

    /// The same answers with the `file` of the sitemap at `path`, which cannot be opened.
    #[must_use]
    pub fn with_unreadable_sitemap(mut self, path: &str, file: SitemapFile) -> Self {
        self.unreadable.push(file.clone());
        self.with_sitemap(path, file, None)
    }

    /// The same answers with an asset of `bytes` at `path`, asked for by the address of its version.
    #[must_use]
    pub fn with_lasting_file(mut self, path: &str, bytes: &[u8], media_type: MediaType) -> Self {
        let file = file(bytes);
        self.files.push((file.clone(), bytes.to_vec()));
        let answer = Answer::Media {
            file,
            media_type,
            lasting: true,
        };
        self.with(path, answer)
    }

    /// The same answers with an error at `path`.
    #[must_use]
    pub fn failing(self, path: &str) -> Self {
        self.script(path, Scripted::Fail)
    }

    /// The same answers with a panic at `path`.
    #[must_use]
    pub fn panicking(self, path: &str) -> Self {
        self.script(path, Scripted::Panic)
    }

    /// The same answers with an empty page of the theme at `path`, once `gate` is open.
    #[must_use]
    pub fn waiting(self, path: &str, gate: &Gate) -> Self {
        self.script(path, Scripted::Wait(gate.clone()))
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(String, Option<String>, Timestamp)>> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The path, query, and moment of each request so far, in order.
    #[must_use]
    pub fn asked(&self) -> Vec<(String, Option<String>, Timestamp)> {
        self.lock().clone()
    }
}

/// A page of a theme that is `html`, with no headers.
#[must_use]
pub fn page(html: &str) -> Answer {
    Answer::Page(site_page(html))
}

/// A page of the route `fallback` that is `html`, with no headers.
#[must_use]
pub fn site_page(html: &str) -> SitePage {
    SitePage {
        status: 200,
        headers: Vec::new(),
        html: html.to_owned(),
        route: Some("fallback".to_owned()),
        kind: None,
        added: Vec::new(),
        feed: None,
        chosen: None,
    }
}

/// What the plugin `acme/shop` gives for its widget `offers`: `html`.
///
/// # Panics
///
/// If `html` cannot be that of one.
#[must_use]
#[expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers: a failure fails the test"
)]
pub fn plugin_widget(html: &str) -> (ExtensionId, WidgetProposal) {
    let json = serde_json::json!({ "widget": "offers", "html": html });
    match read(&json) {
        Ok(Proposal::Widget(widget)) => (ExtensionId::parse("acme/shop").unwrap(), widget),
        other => panic!("{other:?}"),
    }
}

/// What a plugin proposes for the end of the menu at `primary`: the entry `label`, which leads to the front page.
///
/// # Panics
///
/// If `label` cannot be one.
#[must_use]
#[expect(clippy::panic, reason = "a test helper: a failure fails the test")]
pub fn menu_entry(label: &str) -> MenuProposal {
    let entry = serde_json::json!({ "label": label, "address": "/" });
    let json = serde_json::json!({ "menu": "primary", "at": "end", "entry": entry });
    match read(&json) {
        Ok(Proposal::Menu(entry)) => entry,
        other => panic!("{other:?}"),
    }
}

/// The proposal that is written as `json`, made before there is a page.
#[expect(
    clippy::unwrap_used,
    reason = "a helper of tests: a failure fails the test"
)]
fn read(json: &serde_json::Value) -> Result<Proposal, ProposalRefusal> {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let rules = ProposalRules {
        base: &base,
        path: "/",
        made: false,
    };
    let bytes = json.to_string();
    Proposal::parse(bytes.as_bytes(), &rules, |html| Some(html.to_owned()))
}

impl Answers for FakeAnswers {
    type File = Cursor<Vec<u8>>;

    /// Has the item that was set, and says of every place but the search page that it is outside.
    fn find(&self, path: &str, _: Option<&str>, _: Timestamp) -> Result<Finding, AnswerError> {
        match self.scripts.get(path) {
            Some(Scripted::Fail) => Err(AnswerError::Index(IndexError::Damaged {
                reason: "the fake was told to fail".to_owned(),
            })),
            _ => Ok(Finding {
                item: self.items.get(path).cloned(),
                feed: self.feeds.contains(path).then_some(FeedFormat::Rss),
                place: if self.searches.contains(path) {
                    Place::Shown {
                        target: Paged {
                            target: Target::Search,
                            page: PageNumber::FIRST,
                        },
                        address: Address::home(),
                    }
                } else {
                    Place::Outside
                },
            }),
        }
    }

    fn sample(
        &self,
        finding: Finding,
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError> {
        self.answer(finding, &BeforePage::default(), asked, moment)
    }

    fn answer(
        &self,
        _: Finding,
        before: &BeforePage,
        asked: impl FnOnce() -> RequestFacts,
        moment: Timestamp,
    ) -> Result<Answer, AnswerError> {
        let RequestFacts { path, query, .. } = asked();
        let script = self.scripts.get(&path);
        let mut former = self.formers.iter().filter(|(at, _)| *at == path);
        let former = former.find(|_| self.lock().iter().all(|(asked, ..)| *asked != path));
        self.lock().push((path, query, moment));
        if let Some((_, former)) = former {
            return Ok(former.clone());
        }
        let page_there = matches!(script, Some(Scripted::Answer(Answer::Page(_))));
        if let Some(detour) = before.detour.as_ref().filter(|_| page_there) {
            return Ok(match detour {
                Detour::Redirect { to, permanent } => Answer::Detour {
                    location: to.as_str().to_owned(),
                    permanent: *permanent,
                    route: None,
                },
                Detour::Status(status) => {
                    let missing = SitePage {
                        status: status.get(),
                        ..site_page("missing")
                    };
                    Answer::Page(missing)
                }
            });
        }
        match script {
            None | Some(Scripted::Fail) => Ok(Answer::NotFound),
            Some(Scripted::Answer(Answer::Page(page))) => {
                let labels = before.entries.iter().map(|one| one.entry().label.as_str());
                let widgets = before.widgets.iter().map(|(_, one)| one.html().as_str());
                let there = std::iter::once(page.html.as_str());
                let html = there.chain(labels).chain(widgets).collect();
                Ok(Answer::Page(SitePage {
                    html,
                    ..page.clone()
                }))
            }
            Some(Scripted::Answer(answer)) => Ok(answer.clone()),
            Some(Scripted::Panic) => {
                std::panic::resume_unwind(Box::new("the fake was told to panic"))
            }
            Some(Scripted::Wait(gate)) => {
                gate.pass();
                Ok(page(""))
            }
        }
    }

    fn commit(&self) -> &CommitId {
        &self.commit.0
    }

    fn reading(&self, _: Option<ContentId>, _: Timestamp) -> impl Reading {
        NoReading
    }

    /// Fails for a file that [`Self::with_file`] did not give.
    fn open(&self, wanted: &MediaFile, from: u64) -> Result<Self::File, AnswerError> {
        self.files
            .iter()
            .find(|(file, _)| file == wanted)
            .map(|(_, bytes)| {
                let mut opened = Cursor::new(bytes.clone());
                opened.set_position(from);
                opened
            })
            .ok_or_else(|| {
                AnswerError::Media(application::serving::MediaError::Damaged {
                    reason: "the fake has no such file".to_owned(),
                })
            })
    }

    fn open_sitemap(
        &self,
        wanted: &SitemapFile,
        stored: &StoredFile,
    ) -> Result<Option<Self::File>, AnswerError> {
        if self.unreadable.contains(wanted) {
            return Err(AnswerError::Index(IndexError::Damaged {
                reason: "the fake was told to fail".to_owned(),
            }));
        }
        let mut files = self.sitemap.iter();
        let found =
            files.find(|(file, text)| file == wanted && stored_file(text).tag == stored.tag);
        Ok(found.map(|(_, text)| Cursor::new(text.clone().into_bytes())))
    }
}

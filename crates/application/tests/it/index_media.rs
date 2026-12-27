//! Contract tests of what the index keeps of media (specs/037-media-references research R5 and R10).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use application::configuration::ReadError;
use application::content::{ContentEntry, ContentFiles, EntryKind, Formats, SiteRules, split};
use application::index::{
    Among, ContentIndex as _, IndexStore as _, IndexedItem, RebuildError, Search, index_files,
};
use application::markup::{ContentMarkup, Excess, MarkupReport, MarkupRules, Rendered, Source};
use application::media::PictureReader;
use application::repository::Beginning;
use domain::content::{ContentId, ContentKind, ContentPath};
use domain::media::{LocalFacts, PictureSize};
use domain::repository::CommitId;
use domain::search::{SearchTerms, Typed};
use testkit::fakes::{
    FakeContentFiles, FakeFrontMatter, FakeIndex, FakeIndexStore, FakeMarkup, FakeMetrics,
};

use crate::history::{SITE, document, post, published, settings};
use crate::redirect_report::moment;
use crate::support::abs;

/// Tells a picture of 400 × 300 by the word `size` in its beginning.
struct Told;

impl PictureReader for Told {
    fn size(&self, beginning: &[u8]) -> Option<PictureSize> {
        let told = beginning.windows(4).any(|word| word == b"size");
        told.then(|| PictureSize::new(400, 300)).flatten()
    }
}

impl ContentMarkup for Told {
    fn inspect(&self, body: &str, rules: MarkupRules<'_>) -> MarkupReport {
        FakeMarkup.inspect(body, rules)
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

/// The files of a site, of which those in `media/` are asked for their beginnings only.
#[derive(Default)]
struct Files {
    content: FakeContentFiles,
    front_matter: FakeFrontMatter,
    /// The files in `media/`: how large each is, and how it begins; `None` for one that cannot be read.
    media: BTreeMap<PathBuf, Option<(u64, Vec<u8>)>>,
    asked: RefCell<Vec<(PathBuf, usize)>>,
}

fn top() -> &'static Path {
    Path::new(abs("/site"))
}

impl Files {
    fn new(content: &[(&str, &str)]) -> Self {
        let front_matter = FakeFrontMatter::default();
        let content = content
            .iter()
            .fold(FakeContentFiles::default(), |all, (path, text)| {
                let parts = split(text.as_bytes()).unwrap();
                let root = document(parts.front_matter).unwrap();
                front_matter.register(parts.format, parts.front_matter, root);
                all.with_file(&top().join(path), *text)
            });
        Self {
            content,
            front_matter,
            ..Self::default()
        }
    }

    /// The same with `media/<name>`, which begins with `bytes` and is `whole` bytes long.
    fn with(mut self, name: &str, bytes: &[u8], whole: u64) -> Self {
        let path = name
            .split('/')
            .fold(top().join("media"), |to, part| to.join(part));
        self.media.insert(path, Some((whole, bytes.to_vec())));
        self
    }

    fn index(&self, site: &str) -> Result<FakeIndex, RebuildError> {
        let store = FakeIndexStore::default();
        let formats = Formats {
            front_matter: &self.front_matter,
            markup: &Told,
        };
        let site = settings(site);
        index_files(
            (self, top()),
            &CommitId::from_bytes([0; 20]),
            formats,
            &store,
            &FakeMetrics::default(),
            SiteRules::of(&site),
        )
        .map(|_| store.open().unwrap())
    }

    /// The post `a` as the index of this site has it.
    fn post(&self) -> IndexedItem {
        let index = self.index(SITE).unwrap();
        index.get(&id()).unwrap().unwrap()
    }

    /// How much was asked for of the only file, each time.
    fn asked(&self) -> Vec<usize> {
        self.asked.borrow().iter().map(|(_, most)| *most).collect()
    }
}

impl ContentFiles for Files {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        if root != top().join("media") {
            return self.content.entries(root);
        }
        let entries = self.media.keys().map(|path| ContentEntry {
            path: path.strip_prefix(root).unwrap().to_owned(),
            kind: EntryKind::File,
        });
        Ok(entries.collect())
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        self.content.read(path, limit)
    }

    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError> {
        self.asked.borrow_mut().push((path.to_owned(), most));
        let medium = self.media.get(path).ok_or(ReadError::NotFound)?;
        let (whole, bytes) = medium.clone().ok_or_else(|| ReadError::Unreadable {
            reason: "told to fail".to_owned(),
        })?;
        Ok(Beginning {
            whole,
            ..Beginning::of(bytes, most)
        })
    }
}

fn facts(name: &str, bytes: u64, pixels: Option<(u64, u64)>) -> LocalFacts {
    LocalFacts {
        path: domain::repository::RepositoryPath::new(format!("media/{name}")).unwrap(),
        bytes,
        pixels: pixels.and_then(|(width, height)| PictureSize::new(width, height)),
    }
}

/// The post `a`.
fn id() -> ContentId {
    ContentId::new(ContentKind::Post, ContentPath::new("a").unwrap())
}

/// Whether a search for `word` finds a post.
fn finds(index: &FakeIndex, word: &str) -> bool {
    let search = Search {
        terms: &SearchTerms::read(&Typed::new(word), None),
        kinds: &[ContentKind::Post],
        among: Among::All,
        by_date: false,
    };
    index.search(moment(), &search, 0, 10).unwrap().total > 0
}

/// A post whose featured image is `media/<name>`.
fn with_image(name: &str) -> String {
    let image = format!("featured_image = {{ file = \"{name}\", decorative = true }}\n");
    published(&format!("{image}date = 2025-01-02T00:00:00Z"), "Text\n")
}

#[test]
fn every_file_that_an_item_references_is_known_by_its_path() {
    let fields = "featured_image = { file = \"b.jpg\", alt = \"B\" }\n\
                  gallery = [{ file = \"c.jpg\", alt = \"C\" }, { file = \"https://example.com/x.jpg\", alt = \"X\" }]\n\
                  attachments = [\"d.pdf\", \"b.jpg\"]\n\
                  date = 2025-01-02T00:00:00Z\n\
                  [fields]\n\
                  photo = { file = \"e.jpg\", alt = \"E\" }\n\
                  photos = [\"f.mp3\"]\n\
                  note = \"words\"";
    let body = "![A](../../media/a.jpg)\n[P](../../media/p.pdf)\n![S](/media/s.jpg)\n![B](../../media/b.jpg)\n";
    let types = "[fields.posts.photo]\ntype = \"media\"\n[fields.posts.photos]\ntype = \"media\"\nlist = true\n\
                 [fields.posts.note]\ntype = \"text\"\n[fields.posts.usual]\ntype = \"media\"\ndefault = \"u.jpg\"\n";
    let of_a = published(fields, body);
    let mut files = Files::new(&[
        ("content/posts/a.md", &of_a),
        ("content/posts/b.md", &with_image("b.jpg")),
    ]);
    for name in ["a.jpg", "b.jpg", "c.jpg", "e.jpg", "u.jpg", "s.jpg"] {
        files = files.with(name, b"size", 4);
    }
    // What is no picture is not looked into, and what no place shows is not looked at.
    files = files.with("d.pdf", b"size", 9).with("f.mp3", b"size", 8);
    files = files
        .with("p.pdf", b"size", 7)
        .with("other.jpg", b"size", 7);
    let index = files.index(&format!("{SITE}{types}")).unwrap();
    let item = index.get(&id()).unwrap().unwrap();
    let size = Some((400, 300));
    let expected = [
        facts("a.jpg", 4, size),
        facts("b.jpg", 4, size),
        facts("c.jpg", 4, size),
        facts("d.pdf", 9, None),
        facts("e.jpg", 4, size),
        facts("f.mp3", 8, None),
        facts("u.jpg", 4, size),
    ];
    assert_eq!(item.media, expected);
    let html = index.content(&id()).unwrap().unwrap().content.html;
    let with_size = |name: &str, alt: &str| {
        format!("<img src=\"/media/{name}\" alt=\"{alt}\" width=\"400\" height=\"300\">")
    };
    for part in [with_size("a.jpg", "A"), with_size("b.jpg", "B")] {
        assert!(html.contains(&part), "{part}: {html}");
    }
    assert!(
        html.contains("<img src=\"/media/s.jpg\" alt=\"S\">"),
        "{html}"
    );
    // Each file once, though two items have one of them.
    let mut looked: Vec<_> = files.asked.borrow().clone();
    let all = looked.len();
    looked.sort();
    looked.dedup();
    assert_eq!(looked.len(), all);
    assert!(
        !looked
            .iter()
            .any(|(path, _)| path.ends_with("p.pdf") || path.ends_with("other.jpg"))
    );
}

#[test]
fn no_more_of_a_picture_is_read_than_its_size_needs() {
    let begins = |at: usize| [vec![b'x'; at], b"size".to_vec(), vec![b'x'; 2 << 20]].concat();
    let [first, second] = [64 << 10, 1 << 20];
    let (small, largest) = (Some((400, 300)), 64 << 20);
    for (bytes, whole, pixels, asked) in [
        (begins(9), 3 << 20, small, vec![0, first]),
        (begins(first - 4), 3 << 20, small, vec![0, first]),
        (begins(first), 3 << 20, small, vec![0, first, second]),
        (begins(second), 3 << 20, None, vec![0, first, second]),
        // The whole file was read.
        (b"no picture".to_vec(), 10, None, vec![0, first]),
        (Vec::new(), 0, None, vec![0, first]),
        // However it is kept, a larger one has none.
        (begins(9), largest, small, vec![0, first]),
        (begins(9), largest + 1, None, vec![0]),
    ] {
        let post = with_image("a.jpg");
        let files = Files::new(&[("content/posts/a.md", &post)]).with("a.jpg", &bytes, whole);
        assert_eq!(files.post().media, [facts("a.jpg", whole, pixels)]);
        assert_eq!(files.asked(), asked, "{whole}");
    }
}

#[test]
fn a_photo_that_lies_on_its_side_is_as_wide_as_browsers_show_it() {
    let note = |turn: u8| {
        let note = [
            b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0",
            &[turn, 0, 0][..],
        ]
        .concat();
        let length = u8::try_from(note.len() + 2).unwrap();
        [&[0xFF, 0xD8, 0xFF, 0xE1, 0, length][..], &note, b"size"].concat()
    };
    for (turn, size) in [
        (1, (400, 300)),
        (3, (400, 300)),
        (6, (300, 400)),
        (8, (300, 400)),
    ] {
        let post = with_image("a.jpg");
        let files = Files::new(&[("content/posts/a.md", &post)]).with("a.jpg", &note(turn), 50);
        assert_eq!(
            files.post().media,
            [facts("a.jpg", 50, Some(size))],
            "{turn}"
        );
    }
}

#[test]
fn a_name_with_accents_finds_its_file_however_either_is_written() {
    for (written, stored) in [
        ("caf\u{e9}.jpg", "cafe\u{301}.jpg"),
        ("cafe\u{301}.jpg", "caf\u{e9}.jpg"),
    ] {
        let post = with_image(written);
        let files = Files::new(&[("content/posts/a.md", &post)]).with(
            &format!("2026/{stored}"),
            b"size",
            4,
        );
        let files = files.with(stored, b"size", 4);
        assert_eq!(
            files.post().media,
            [facts("caf\u{e9}.jpg", 4, Some((400, 300)))]
        );
    }
}

#[test]
fn a_file_that_cannot_be_read_stops_the_rebuild() {
    let body = post("a", "![A](../../media/a.jpg)\n");
    for text in [with_image("a.jpg"), body] {
        let mut files = Files::new(&[("content/posts/a.md", &text)]);
        files.media.insert(top().join("media").join("a.jpg"), None);
        let error = files.index(SITE).unwrap_err();
        assert_eq!(error.kind(), "damaged", "{error}");
        assert!(error.to_string().contains("media/a.jpg"), "{error}");
    }
}

/// Browsers get the default of a field too, and nobody checks whether its file is there.
#[test]
fn a_default_that_leads_nowhere_is_not_known() {
    let types = "[fields.posts.usual]\ntype = \"media\"\ndefault = \"gone.jpg\"\n";
    let files = Files::new(&[("content/posts/a.md", &post("a", "Text\n"))]);
    let index = files.index(&format!("{SITE}{types}")).unwrap();
    let item = index.get(&id()).unwrap().unwrap();
    assert_eq!(item.media, []);
}

#[test]
fn the_texts_of_media_are_found_by_a_search() {
    let fields = "featured_image = { file = \"a.jpg\", alt = \"heron\", caption = \"dawn\" }\n\
                  gallery = [{ file = \"a.jpg\", alt = \"otter\", caption = \"dusk\" }]\n\
                  attachments = [{ file = \"r.pdf\", name = \"timetable\", caption = \"winter\" }]\n\
                  date = 2025-01-02T00:00:00Z";
    let files = Files::new(&[("content/posts/a.md", &published(fields, "Text\n"))]);
    let files = files.with("a.jpg", b"size", 4).with("r.pdf", b"", 0);
    let index = files.index(SITE).unwrap();
    for (word, found) in [
        ("heron", true),
        ("dawn", true),
        ("otter", true),
        ("dusk", true),
        ("timetable", true),
        ("winter", true),
        ("text", true),
        ("pdf", false),
    ] {
        assert_eq!(finds(&index, word), found, "{word}");
    }
}

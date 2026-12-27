//! The `ContentFiles` and `FrontMatter` conformance suites against the fakes, and against
//! implementations that break a rule, which the suites must reject (contracts/library-api.md).

use std::path::{Path, PathBuf};

use application::configuration::{Key, Node, Position, ReadError, Value};
use application::content::{ContentEntry, ContentFiles, EntryKind, FrontMatter, FrontMatterFormat};
use application::repository::Beginning;
use domain::content::ContentItem;
use testkit::conformance::content_files::{self, Tree};
use testkit::conformance::front_matter::{self, Samples};
use testkit::content::{SAMPLE_ITEMS, sample_items};
use testkit::fakes::{FakeContentFiles, FakeFrontMatter};

fn entry(path: &str, kind: EntryKind) -> ContentEntry {
    ContentEntry {
        path: PathBuf::from(path),
        kind,
    }
}

/// A content folder holding files, a link, an unreadable folder, and something else.
fn fake() -> FakeContentFiles {
    let root = Path::new("/site/content");
    FakeContentFiles::default()
        .with_file(&root.join("posts/b.md"), "+++\n+++\n")
        .with_file(&root.join("posts/a-b.md"), "")
        .with_file(&root.join("posts/a/z.md"), "z")
        .with_file(&root.join("pages/about.md"), "about")
        .with_link(&root.join("pages/linked.md"))
        .with_unreadable(&root.join("pages/locked"), "permission denied")
        .with_file(&root.join("pages/locked/hidden.md"), "never listed")
        .with_other(&root.join("pages/pipe"))
        .with_link(Path::new("/site/linked"))
        .with_file(Path::new("/site/file"), "x")
        .with_folder(&root.join("pages/empty"))
}

fn tree() -> Tree<'static> {
    Tree {
        root: Path::new("/site/content"),
        entries: vec![
            entry("posts/b.md", EntryKind::File),
            entry("posts/a-b.md", EntryKind::File),
            entry("posts/a/z.md", EntryKind::File),
            entry("pages/about.md", EntryKind::File),
            entry("pages/linked.md", EntryKind::Link),
            entry(
                "pages/locked",
                EntryKind::Unreadable("permission denied".to_owned()),
            ),
            entry("pages/pipe", EntryKind::Other),
        ],
        files: vec![
            (PathBuf::from("posts/b.md"), b"+++\n+++\n".to_vec()),
            (PathBuf::from("posts/a-b.md"), Vec::new()),
            (PathBuf::from("posts/a/z.md"), b"z".to_vec()),
            (PathBuf::from("pages/about.md"), b"about".to_vec()),
        ],
        missing: Path::new("/site/missing"),
        linked_root: Some(Path::new("/site/linked")),
        file_root: Path::new("/site/file"),
    }
}

#[test]
fn the_fake_refuses_to_read_anything_but_a_file() {
    let files = fake();
    for path in ["/site/content/pages/empty", "/site/content/pages/pipe"] {
        assert!(matches!(
            files.read(Path::new(path), u64::MAX),
            Err(ReadError::Unreadable { .. })
        ));
    }
    let relative = FakeContentFiles::default().with_file(Path::new("posts/a.md"), "a");
    assert_eq!(
        relative.entries(Path::new("posts")),
        Ok(vec![entry("a.md", EntryKind::File)])
    );
}

#[test]
fn the_fake_content_files_conform() {
    let files = fake();
    content_files::check(&files, &tree()).unwrap();
    assert!(
        files
            .reads()
            .contains(&PathBuf::from("/site/content/posts/b.md"))
    );
}

/// Breaks one rule of the port on top of the fake.
enum Broken {
    Reversed,
    FollowsLinks,
    NoLimit,
    LinkedRootListed,
    Whole,
    BeginsLinks,
}

struct BrokenFiles(Broken, FakeContentFiles);

impl ContentFiles for BrokenFiles {
    fn entries(&self, root: &Path) -> Result<Vec<ContentEntry>, ReadError> {
        match self.0 {
            Broken::LinkedRootListed if root == Path::new("/site/linked") => Ok(Vec::new()),
            Broken::Reversed => self.1.entries(root).map(|mut e| {
                e.reverse();
                e
            }),
            _ => self.1.entries(root),
        }
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
        match self.0 {
            Broken::FollowsLinks if path.ends_with("linked.md") => Ok(Vec::new()),
            Broken::NoLimit => self.1.read(path, u64::MAX),
            _ => self.1.read(path, limit),
        }
    }

    fn beginning(&self, path: &Path, most: usize) -> Result<Beginning, ReadError> {
        match self.0 {
            Broken::Whole => self.1.beginning(path, usize::MAX),
            Broken::BeginsLinks if path.ends_with("linked.md") => {
                Ok(Beginning::of(Vec::new(), most))
            }
            _ => self.1.beginning(path, most),
        }
    }
}

#[test]
fn content_files_that_break_a_rule_are_rejected() {
    for (broken, rule) in [
        (Broken::Reversed, "in order of path"),
        (Broken::FollowsLinks, "reading a link"),
        (Broken::NoLimit, "TooLarge"),
        (Broken::LinkedRootListed, "linked folder"),
        (Broken::Whole, "must be its first bytes"),
        (Broken::BeginsLinks, "the beginning of a link"),
    ] {
        let error = content_files::check(&BrokenFiles(broken, fake()), &tree()).unwrap_err();
        assert!(error.contains(rule), "{error}");
    }
}

fn node(line: u32, value: Value) -> Node {
    Node {
        position: Position::new(line, 1),
        value,
    }
}

fn table(entries: Vec<(&str, Node)>) -> Node {
    let entries = entries
        .into_iter()
        .map(|(name, node)| {
            let key = Key {
                name: name.to_owned(),
                position: node.position,
            };
            (key, node)
        })
        .collect();
    node(1, Value::Table(entries))
}

const SAMPLES: Samples<'static> = Samples {
    same: ["title = \"Hi\"\n", "title: Hi\n"],
    duplicate: ["a = 1\na = 2\n", "a: 1\na: 2\n"],
    broken: ["= x", "a: [\n"],
    items: &[],
};

/// The samples, with items to render.
fn samples(items: &[ContentItem]) -> Samples<'_> {
    Samples { items, ..SAMPLES }
}

fn front_matter_fake() -> FakeFrontMatter {
    let [toml, yaml] = SAMPLES.same;
    let error = |line| vec![(Position::new(line, 1), "bad".to_owned())];
    let mut fake = FakeFrontMatter::default()
        .with_document(
            FrontMatterFormat::Toml,
            toml,
            table(vec![("title", node(1, Value::String("Hi".to_owned())))]),
        )
        .with_document(
            FrontMatterFormat::Yaml,
            yaml,
            table(vec![("title", node(1, Value::String("Hi".to_owned())))]),
        );
    for format in FrontMatterFormat::ALL {
        fake = fake.with_document(format, "", node(1, Value::Table(Vec::new())));
    }
    for (format, text) in FrontMatterFormat::ALL.into_iter().zip(SAMPLES.duplicate) {
        fake = fake.with_errors(format, text, error(2));
    }
    fake
}

#[test]
fn the_fake_front_matter_conforms() {
    let items = sample_items();
    assert_eq!(items.len(), SAMPLE_ITEMS);
    front_matter::check(&front_matter_fake(), &samples(&items)).unwrap();
    assert_eq!(FrontMatterFormat::Toml.delimiter(), "+++");
    assert_eq!(FrontMatterFormat::Yaml.delimiter(), "---");
    assert_eq!(FrontMatterFormat::Toml.name(), "TOML");
    assert_eq!(FrontMatterFormat::Yaml.name(), "YAML");
}

/// Breaks one rule of the port on top of the fake.
struct BrokenFrontMatter(u8, FakeFrontMatter);

impl FrontMatter for BrokenFrontMatter {
    fn parse(
        &self,
        format: FrontMatterFormat,
        text: &str,
    ) -> Result<Node, Vec<(Position, String)>> {
        match (self.0, format) {
            (0, FrontMatterFormat::Yaml) if text == SAMPLES.same[1] => Ok(table(vec![(
                "title",
                node(1, Value::String("Ho".to_owned())),
            )])),
            (1, _) if text.is_empty() => Ok(node(1, Value::Nothing)),
            (6, FrontMatterFormat::Yaml) if text == SAMPLES.same[1] => {
                Err(vec![(Position::new(1, 1), "refused".to_owned())])
            }
            (2, _) if text == SAMPLES.duplicate[0] => Ok(node(1, Value::Table(Vec::new()))),
            (3, _) => self.1.parse(format, text).map_err(|_| {
                vec![
                    (Position::new(2, 1), "b".to_owned()),
                    (Position::new(1, 1), "a".to_owned()),
                ]
            }),
            _ => self.1.parse(format, text),
        }
    }

    fn render(&self, format: FrontMatterFormat, item: &ContentItem) -> String {
        match self.0 {
            4 => "not rendered\n".to_owned(),
            5 => self.1.render(format, item).trim_end().to_owned(),
            _ => self.1.render(format, item),
        }
    }
}

#[test]
fn front_matter_that_breaks_a_rule_is_rejected() {
    for (broken, rule) in [
        (0, "same tree"),
        (1, "empty table"),
        (2, "given twice"),
        (3, "in order"),
        (4, "rendered item"),
        (5, "rendered item"),
        (6, "same tree"),
    ] {
        let items = sample_items();
        let error = front_matter::check(
            &BrokenFrontMatter(broken, front_matter_fake()),
            &samples(&items),
        )
        .unwrap_err();
        assert!(error.contains(rule), "{broken}: {error}");
    }
}

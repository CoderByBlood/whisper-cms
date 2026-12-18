//! The in-memory fake of the `FrontMatter` port.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use application::configuration::{Node, Position};
use application::content::{FrontMatter, FrontMatterFormat, document};
use domain::content::ContentItem;

/// What parsing a text gives.
type Parsed = Result<Node, Vec<(Position, String)>>;

/// Parses only the texts it was given or rendered, to their trees; any other text is a syntax
/// error on its first line. Rendering an item gives a text naming it and registers the item's
/// document under that text, so that parsing reads it back.
#[derive(Debug, Default)]
pub struct FakeFrontMatter {
    // Rendering registers documents through `&self`; a `Mutex` keeps the fake `Sync`.
    documents: Mutex<BTreeMap<(FrontMatterFormat, String), Parsed>>,
}

impl FakeFrontMatter {
    /// A fake in which parsing `text` as `format` gives `root`.
    #[must_use]
    pub fn with_document(self, format: FrontMatterFormat, text: &str, root: Node) -> Self {
        self.insert(format, text, Ok(root));
        self
    }

    /// A fake in which parsing `text` as `format` fails with `errors`.
    #[must_use]
    pub fn with_errors(
        self,
        format: FrontMatterFormat,
        text: &str,
        errors: Vec<(Position, String)>,
    ) -> Self {
        self.insert(format, text, Err(errors));
        self
    }

    /// Makes parsing `text` as `format` give `root` from now on.
    pub fn register(&self, format: FrontMatterFormat, text: &str, root: Node) {
        self.insert(format, text, Ok(root));
    }

    fn insert(&self, format: FrontMatterFormat, text: &str, parsed: Parsed) {
        self.documents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((format, text.to_owned()), parsed);
    }
}

impl FrontMatter for FakeFrontMatter {
    fn parse(&self, format: FrontMatterFormat, text: &str) -> Parsed {
        self.documents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(format, text.to_owned()))
            .cloned()
            .unwrap_or_else(|| {
                Err(vec![(
                    Position::new(1, 1),
                    "not a document this fake knows".to_owned(),
                )])
            })
    }

    fn render(&self, format: FrontMatterFormat, item: &ContentItem) -> String {
        let text = format!("rendered {} {}\n", format.name(), item.id());
        self.insert(format, &text, Ok(document(item)));
        text
    }
}

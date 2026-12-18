//! The encoding of an indexed item and of the build record, the same for every engine (research
//! R8).
//!
//! A record is a version byte, the kind, then every field as text, each prefixed with its length
//! as four little-endian bytes; an optional field is a byte saying whether it is present. Dates
//! are stored as written and decoded in the index's time zone, so a record decodes only through
//! the `domain` constructors: anything they refuse is reported as damage, never accepted. The
//! item's `visible_from` follows (a tag byte, and for `From` its instant as a little-endian count
//! of nanoseconds), and must agree with the item's own status and date (specs/011-publishing-states
//! research R7). Then come the terms the item lists, as written, and the terms it has once
//! resolved, sorted and without repeats (specs/012-taxonomies research R5). A list is its length as
//! four little-endian bytes, then its elements.

use domain::configuration::TimeZoneName;
use std::collections::BTreeSet;

use domain::content::{
    Assignments, ContentDate, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle,
    Dates, Details, Excerpt, FeaturedImage, Page, Post, Slug, Taxonomies, Taxonomy, TaxonomySlug,
    Term, TermDescription, TermId, TermName, TermPath, VisibleFrom, WrittenDate,
};
use domain::policy::IdentityName;
use domain::repository::CommitId;
use jiff::Timestamp;

use super::ports::{INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexedItem, IndexedTerm};

/// The version of the record layout below; part of `INDEX_SCHEMA_VERSION`.
const RECORD_VERSION: u8 = 3;
const POST: u8 = 0;
const PAGE: u8 = 1;
const ALWAYS: u8 = 0;
const FROM: u8 = 1;
const NEVER: u8 = 2;

/// `item` as one record.
///
/// ```
/// use application::index::{IndexedItem, decode_item, encode_item};
/// use domain::configuration::TimeZoneName;
/// use domain::content::{Assignments, ContentItem, ContentPath, ContentStatus, ContentTitle, Dates, Details, Page, Slug};
/// use domain::policy::IdentityName;
///
/// let details = Details {
///     title: ContentTitle::new("About")?,
///     slug: Slug::new("about")?,
///     status: ContentStatus::Draft,
///     author: IdentityName::new("ana")?,
///     dates: Dates::default(),
///     excerpt: None,
///     featured_image: None,
///     terms: Assignments::default(),
/// };
/// let page = Page::new(ContentPath::new("about")?, details, None)?;
/// let item = IndexedItem::new(ContentItem::Page(page), "Hello\n".to_owned());
/// let zone = TimeZoneName::utc();
/// assert_eq!(decode_item(&encode_item(&item), &zone), Ok(item));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn encode_item(item: &IndexedItem) -> Vec<u8> {
    let details = item.item.details();
    let dates = details.dates;
    let written = |date: Option<&ContentDate>| date.map(|date| date.written().to_string());
    let mut record = Record(vec![RECORD_VERSION]);
    match &item.item {
        ContentItem::Post(_) => record.byte(POST),
        ContentItem::Page(_) => record.byte(PAGE),
    }
    record.text(item.item.path().as_str());
    record.text(details.title.as_str());
    record.text(details.slug.as_str());
    record.text(details.status.as_str());
    record.text(details.author.as_str());
    record.optional(written(dates.date()).as_deref());
    record.optional(written(dates.updated()).as_deref());
    record.optional(details.excerpt.as_ref().map(Excerpt::as_str));
    record.optional(details.featured_image.as_ref().map(FeaturedImage::as_str));
    match &item.item {
        ContentItem::Post(post) => record.byte(u8::from(post.sticky())),
        ContentItem::Page(page) => record.optional(page.parent().map(ContentPath::as_str)),
    }
    match item.visible_from {
        VisibleFrom::Always => record.byte(ALWAYS),
        VisibleFrom::From(instant) => {
            record.byte(FROM);
            record
                .0
                .extend_from_slice(&instant.as_nanosecond().to_le_bytes());
        }
        VisibleFrom::Never => record.byte(NEVER),
    }
    let assignments: Vec<_> = details.terms.iter().collect();
    record.length(assignments.len());
    for (taxonomy, paths) in assignments {
        record.text(taxonomy.as_str());
        record.length(paths.len());
        for path in paths {
            record.text(path.as_str());
        }
    }
    record.length(item.terms.len());
    for term in &item.terms {
        record.text(term.taxonomy().as_str());
        record.text(term.path().as_str());
    }
    record.text(&item.body);
    record.0
}

/// The item `bytes` holds, its dates meaning instants in `zone`.
///
/// # Errors
///
/// [`IndexError::Damaged`] when `bytes` is not a whole record of a valid item.
pub fn decode_item(bytes: &[u8], zone: &TimeZoneName) -> Result<IndexedItem, IndexError> {
    let mut reader = Reader(bytes);
    if reader.byte()? != RECORD_VERSION {
        return Err(damaged("unknown record version"));
    }
    let kind = reader.byte()?;
    let path = ContentPath::new(reader.text()?).map_err(invalid)?;
    let title = ContentTitle::new(reader.text()?).map_err(invalid)?;
    let slug = Slug::new(reader.text()?).map_err(invalid)?;
    let status = ContentStatus::parse(reader.text()?).map_err(invalid)?;
    let author = IdentityName::new(reader.text()?).map_err(invalid)?;
    let date = reader
        .optional()?
        .map(|text| content_date(text, zone))
        .transpose()?;
    let updated = reader
        .optional()?
        .map(|text| content_date(text, zone))
        .transpose()?;
    let dates = Dates::new(date, updated).map_err(invalid)?;
    let excerpt = reader
        .optional()?
        .map(Excerpt::new)
        .transpose()
        .map_err(invalid)?;
    let featured_image = reader
        .optional()?
        .map(FeaturedImage::parse)
        .transpose()
        .map_err(invalid)?;
    // The assignments come after the kind-specific part and the visibility; they are read into
    // `details` only once those are read, so `Post::new` and `Page::new` check the rest first.
    let details = Details {
        title,
        slug,
        status,
        author,
        dates,
        excerpt,
        featured_image,
        terms: Assignments::default(),
    };
    let item = match kind {
        POST => {
            let sticky = match reader.byte()? {
                0 => false,
                1 => true,
                _ => return Err(damaged("a flag is neither 0 nor 1")),
            };
            ContentItem::Post(Post::new(path, details, sticky).map_err(invalid)?)
        }
        PAGE => {
            let parent = reader
                .optional()?
                .map(ContentPath::new)
                .transpose()
                .map_err(invalid)?;
            ContentItem::Page(Page::new(path, details, parent).map_err(invalid)?)
        }
        _ => return Err(damaged("unknown item kind")),
    };
    let visible_from = match reader.byte()? {
        ALWAYS => VisibleFrom::Always,
        FROM => reader
            .array()
            .map(i128::from_le_bytes)
            .and_then(|nanoseconds| Timestamp::from_nanosecond(nanoseconds).map_err(invalid))
            .map(VisibleFrom::From)?,
        NEVER => VisibleFrom::Never,
        _ => return Err(damaged("unknown visibility")),
    };
    agrees(&item, visible_from)?;
    let assignments = (0..reader.length()?).try_fold(Assignments::default(), |terms, _| {
        let taxonomy = TaxonomySlug::new(reader.text()?).map_err(invalid)?;
        let paths = (0..reader.length()?)
            .map(|_| {
                reader
                    .text()
                    .and_then(|text| TermPath::new(text).map_err(invalid))
            })
            .collect::<Result<Vec<_>, _>>()?;
        terms.with(taxonomy, paths).map_err(invalid)
    })?;
    let item = item.with_terms(assignments);
    let terms = (0..reader.length()?)
        .map(|_| {
            let taxonomy = TaxonomySlug::new(reader.text()?).map_err(invalid)?;
            TermPath::new(reader.text()?)
                .map(|path| TermId::new(taxonomy, path))
                .map_err(invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !terms.is_sorted_by(|a, b| a < b) {
        return Err(damaged("the terms are not sorted, or repeated"));
    }
    let body = reader.text()?.to_owned();
    reader.end()?;
    Ok(IndexedItem {
        item,
        body,
        visible_from,
        terms,
    })
}

/// `Ok` when `visible_from` can be `item`'s: its own value for a post, and for a page no earlier
/// than its own, since the pages above it may only make it later.
fn agrees(item: &ContentItem, visible_from: VisibleFrom) -> Result<(), IndexError> {
    let own = VisibleFrom::of(item.details());
    let agrees = match item {
        ContentItem::Post(_) => visible_from == own,
        ContentItem::Page(_) => visible_from.later(own) == visible_from,
    };
    if agrees {
        Ok(())
    } else {
        Err(damaged(
            "the visibility disagrees with the item's status and date",
        ))
    }
}

/// `build` as one record: the schema version as four little-endian bytes, the numbers of posts
/// and of pages as eight each, then the commit and the time zone as texts, the default category,
/// and the declared taxonomies, each as its slug, name, whether it is hierarchical, and a byte of
/// the kinds it classifies (1 posts, 2 pages, 3 both).
///
/// ```
/// use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, decode_build, encode_build};
/// use domain::configuration::TimeZoneName;
/// use domain::repository::CommitId;
///
/// let build = IndexBuild {
///     schema_version: INDEX_SCHEMA_VERSION,
///     commit: CommitId::from_bytes([1; 20]),
///     zone: TimeZoneName::utc(),
///     posts: 3,
///     pages: 2,
///     taxonomies: domain::content::Taxonomies::default(),
/// };
/// assert_eq!(decode_build(&encode_build(&build)), Ok(build));
/// ```
#[must_use]
pub fn encode_build(build: &IndexBuild) -> Vec<u8> {
    let mut record = Record(build.schema_version.to_le_bytes().to_vec());
    record.0.extend_from_slice(&build.posts.to_le_bytes());
    record.0.extend_from_slice(&build.pages.to_le_bytes());
    record.text(build.commit.as_str());
    record.text(build.zone.as_str());
    let taxonomies = &build.taxonomies;
    record.optional(taxonomies.default_category().map(TermPath::as_str));
    let declared: Vec<&Taxonomy> = taxonomies.declared().collect();
    record.length(declared.len());
    for taxonomy in declared {
        record.text(taxonomy.slug().as_str());
        record.text(taxonomy.name().as_str());
        record.byte(u8::from(taxonomy.hierarchical()));
        record.byte(
            u8::from(taxonomy.classifies(ContentKind::Post))
                | (u8::from(taxonomy.classifies(ContentKind::Page)) << 1),
        );
    }
    record.0
}

/// Reads a build record written by [`encode_build`]. Its schema version is read first, so a
/// record of another schema is reported as stale whatever follows it.
///
/// # Errors
///
/// [`IndexError::Stale`] for a record of another schema version, and [`IndexError::Damaged`]
/// for any other record that [`encode_build`] cannot write.
pub fn decode_build(bytes: &[u8]) -> Result<IndexBuild, IndexError> {
    let mut reader = Reader(bytes);
    let schema_version = u32::from_le_bytes(reader.array()?);
    if schema_version != INDEX_SCHEMA_VERSION {
        return Err(IndexError::Stale {
            found: schema_version,
        });
    }
    let posts = u64::from_le_bytes(reader.array()?);
    let pages = u64::from_le_bytes(reader.array()?);
    let commit = CommitId::parse(reader.text()?).map_err(invalid)?;
    let zone = TimeZoneName::parse(reader.text()?).map_err(invalid)?;
    let default_category = reader
        .optional()?
        .map(TermPath::new)
        .transpose()
        .map_err(invalid)?;
    let declared = (0..reader.length()?)
        .map(|_| {
            let slug = TaxonomySlug::new(reader.text()?).map_err(invalid)?;
            let name = TermName::new(reader.text()?).map_err(invalid)?;
            let hierarchical = reader.flag()?;
            // Bits other than the two kinds' are damage; no kind at all is refused by `Taxonomy`.
            let bits = Some(reader.byte()?)
                .filter(|bits| bits & !3 == 0)
                .ok_or_else(|| damaged("unknown kinds"))?;
            let kinds: BTreeSet<ContentKind> = ContentKind::ALL
                .into_iter()
                .zip([1, 2])
                .filter(|(_, bit)| bits & bit != 0)
                .map(|(kind, _)| kind)
                .collect();
            Taxonomy::new(slug, name, hierarchical, kinds).map_err(invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let taxonomies = Taxonomies::new(declared, default_category).map_err(invalid)?;
    reader.end()?;
    Ok(IndexBuild {
        schema_version,
        commit,
        zone,
        posts,
        pages,
        taxonomies,
    })
}

/// `term` as one record: the version byte, its taxonomy, path, name, and optional description as
/// texts, a byte saying whether it is defined, and its numbers of posts and pages as eight
/// little-endian bytes each.
///
/// ```
/// use application::index::{IndexedTerm, decode_term, encode_term};
/// use domain::content::{TaxonomySlug, Term, TermId, TermPath};
///
/// let term = IndexedTerm {
///     term: Term::undefined(TermId::new(TaxonomySlug::tags(), TermPath::new("rust")?)),
///     posts: 3,
///     pages: 0,
/// };
/// assert_eq!(decode_term(&encode_term(&term)), Ok(term));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn encode_term(term: &IndexedTerm) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    let id = term.term.id();
    record.text(id.taxonomy().as_str());
    record.text(id.path().as_str());
    record.text(term.term.name().as_str());
    record.optional(term.term.description().map(TermDescription::as_str));
    record.byte(u8::from(term.term.is_defined()));
    record.0.extend_from_slice(&term.posts.to_le_bytes());
    record.0.extend_from_slice(&term.pages.to_le_bytes());
    record.0
}

/// The term `bytes` holds.
///
/// # Errors
///
/// [`IndexError::Damaged`] when `bytes` is not a whole record of a valid term, or holds an
/// undefined term with a name or description of its own.
pub fn decode_term(bytes: &[u8]) -> Result<IndexedTerm, IndexError> {
    let mut reader = Reader(bytes);
    if reader.byte()? != RECORD_VERSION {
        return Err(damaged("unknown record version"));
    }
    let taxonomy = TaxonomySlug::new(reader.text()?).map_err(invalid)?;
    let path = TermPath::new(reader.text()?).map_err(invalid)?;
    let name = TermName::new(reader.text()?).map_err(invalid)?;
    let description = reader
        .optional()?
        .map(TermDescription::new)
        .transpose()
        .map_err(invalid)?;
    let id = TermId::new(taxonomy, path);
    let term = if reader.flag()? {
        Term::defined(id, name, description)
    } else {
        Some(Term::undefined(id))
            .filter(|term| term.name() == &name && description.is_none())
            .ok_or_else(|| damaged("an undefined term has a name or description of its own"))?
    };
    let posts = u64::from_le_bytes(reader.array()?);
    let pages = u64::from_le_bytes(reader.array()?);
    reader.end()?;
    Ok(IndexedTerm { term, posts, pages })
}

/// The date `text` means in `zone`.
fn content_date(text: &str, zone: &TimeZoneName) -> Result<ContentDate, IndexError> {
    WrittenDate::parse(text)
        .and_then(|written| ContentDate::new(written, zone))
        .map_err(invalid)
}

/// The damage a value the domain refuses means.
fn invalid(error: impl std::fmt::Display) -> IndexError {
    damaged(&format!("a record holds an invalid value: {error}"))
}

/// Damage described by `reason`.
fn damaged(reason: &str) -> IndexError {
    IndexError::Damaged {
        reason: reason.to_owned(),
    }
}

/// A record being written.
struct Record(Vec<u8>);

impl Record {
    fn byte(&mut self, byte: u8) {
        self.0.push(byte);
    }

    fn text(&mut self, text: &str) {
        // Every text is shorter than 4 GiB: content files are at most 16 MiB (feature 09).
        let length = u32::try_from(text.len()).unwrap_or(u32::MAX);
        self.0.extend_from_slice(&length.to_le_bytes());
        self.0.extend_from_slice(text.as_bytes());
    }

    fn length(&mut self, length: usize) {
        // Every list is short: at most 100 terms a taxonomy, 32 taxonomies.
        let length = u32::try_from(length).unwrap_or(u32::MAX);
        self.0.extend_from_slice(&length.to_le_bytes());
    }

    fn optional(&mut self, text: Option<&str>) {
        match text {
            Some(text) => {
                self.byte(1);
                self.text(text);
            }
            None => self.byte(0),
        }
    }
}

/// The rest of a record being read.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], IndexError> {
        let (taken, rest) = self
            .0
            .split_at_checked(count)
            .ok_or_else(|| damaged("a record ends early"))?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], IndexError> {
        self.take(N)
            .map(|bytes| <[u8; N]>::try_from(bytes).unwrap_or([0; N]))
    }

    fn end(&self) -> Result<(), IndexError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(damaged("a record has bytes after its end"))
        }
    }

    fn byte(&mut self) -> Result<u8, IndexError> {
        self.take(1)
            .map(|bytes| bytes.first().copied().unwrap_or_default())
    }

    fn text(&mut self) -> Result<&'a str, IndexError> {
        let length = <[u8; 4]>::try_from(self.take(4)?).unwrap_or_default();
        // A length that does not fit in memory cannot be followed by that many bytes.
        let length = usize::try_from(u32::from_le_bytes(length)).unwrap_or(usize::MAX);
        std::str::from_utf8(self.take(length)?).map_err(|_| damaged("a text is not UTF-8"))
    }

    fn length(&mut self) -> Result<u32, IndexError> {
        self.array().map(u32::from_le_bytes)
    }

    fn flag(&mut self) -> Result<bool, IndexError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(damaged("a flag is neither 0 nor 1")),
        }
    }

    fn optional(&mut self) -> Result<Option<&'a str>, IndexError> {
        match self.byte()? {
            0 => Ok(None),
            1 => self.text().map(Some),
            _ => Err(damaged("a flag is neither 0 nor 1")),
        }
    }
}

//! The encoding of an indexed item and of the build record, the same for every engine (research
//! R8).
//!
//! A record is a version byte, the item's shape (dated or hierarchical), its kind's folder name
//! (specs/013-custom-content-types research R11), then every field as text, each prefixed with its length
//! as four little-endian bytes; an optional field is a byte saying whether it is present. Dates
//! are stored in UTC. A record decodes only through
//! the `domain` constructors: anything they refuse is reported as damage, never accepted. The
//! item's `visible_from` follows (a tag byte, and for `From` its instant as a little-endian count
//! of nanoseconds), and must agree with the item's own status and date (specs/011-publishing-states
//! research R7). Then come the terms the item lists, as written, and the terms it has once
//! resolved, sorted and without repeats (specs/012-taxonomies research R5), then its custom
//! fields by name, each value a tag byte and the value (specs/013-custom-content-types research
//! R11), decoded through the declaration of its kind in the build record, then its address if it
//! has one, as a presence byte and its segments (specs/014-permalinks-url-resolution research R8),
//! and what is known of the files in `media/` that it references (specs/037-media-references).
//! A list is its length as four little-endian bytes, then its elements.

use domain::address::{
    Address, AddressKey, FrontPage, PerPage, Permalinks, Segment, Structure, Target,
};
use domain::configuration::{Fingerprint, TimeZoneName};
use std::collections::{BTreeMap, BTreeSet};

use domain::component::ComponentTag;
use domain::content::{
    Assignments, ContentDate, ContentId, ContentItem, ContentKind, ContentPath, ContentStatus,
    ContentTitle, ContentType, ContentTypes, Dates, Details, Excerpt, FieldDeclaration, FieldName,
    FieldOptions, FieldRules, FieldType, FieldValue, Fields, Page, PatternName, Post, Slug,
    Taxonomies, Taxonomy, TaxonomySlug, Term, TermDescription, TermId, TermName, TermPath,
    TypeSlug, VisibleFrom,
};
use domain::html::{Anchor, KeptUse, OutlineEntry, RenderedContent};
use domain::media::{
    Alt, Attachments, Gallery, LibraryName, LocalFacts, MediaText, Medium, PictureSize,
};
use domain::policy::{ExtensionId, IdentityName};
use domain::redirect::{Declared, Destination, Holder, StoredRedirect};
use domain::repository::{CommitId, RepositoryPath};
use domain::search::Language;
use domain::template::{Decimal, TemplateName, Value as Shown};
use jiff::Timestamp;

use super::ports::{
    FormerAddress, INDEX_SCHEMA_VERSION, IndexBuild, IndexError, IndexedItem, IndexedTerm,
    StoredContent, UsesNotShown,
};
use super::states::{ItemState, RecordName, RecordState, Used};
use crate::configuration::{Key, Node, Position, Value};
use crate::content::fields::{field_value, written};
use crate::discovery::{Made, StoredFile};

/// The version of the record layout below; part of `INDEX_SCHEMA_VERSION`.
const RECORD_VERSION: u8 = 7;
const DATED: u8 = 0;
const HIERARCHICAL: u8 = 1;
const ALWAYS: u8 = 0;
const FROM: u8 = 1;
const NEVER: u8 = 2;
/// The tags of a field value.
const TEXT: u8 = 0;
const INTEGER: u8 = 1;
const DECIMAL: u8 = 2;
const BOOLEAN: u8 = 3;
const DATE: u8 = 4;
const LIST: u8 = 5;
const TABLE: u8 = 6;
// The tags of an address's target.
const ITEM: u8 = 0;
const TERM: u8 = 1;
const LISTING: u8 = 2;
const SHAPED: u8 = 3;
// The tags of other names of records.
const FORMER: u8 = 4;
const PATTERN: u8 = 5;
const ADDRESS: u8 = 6;
const REDIRECT: u8 = 7;
// The tags of a declared redirect's destination.
const SITE: u8 = 0;
const ELSEWHERE: u8 = 1;

/// `item` as one record.
///
/// ```
/// use application::index::{IndexedItem, decode_item, encode_item};
/// use domain::configuration::TimeZoneName;
/// use domain::content::{Assignments, ContentItem, ContentKind, ContentPath, ContentStatus, ContentTitle, ContentTypes, Dates, Details, Fields, Page, Slug};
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
///     gallery: domain::media::Gallery::default(),
///     attachments: domain::media::Attachments::default(),
///     template: None,
///     terms: Assignments::default(),
///     fields: Fields::default(),
/// };
/// let page = Page::new(ContentKind::Page, ContentPath::new("about")?, details, None)?;
/// let item = IndexedItem::new(ContentItem::Page(page), "Hello\n".to_owned());
/// let types = ContentTypes::default();
/// assert_eq!(decode_item(&encode_item(&item), &types), Ok(item));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn encode_item(item: &IndexedItem) -> Vec<u8> {
    let details = item.item.details();
    let dates = details.dates;
    let written = |date: Option<&ContentDate>| date.map(ToString::to_string);
    let mut record = Record(vec![RECORD_VERSION]);
    match &item.item {
        ContentItem::Post(_) => record.byte(DATED),
        ContentItem::Page(_) => record.byte(HIERARCHICAL),
    }
    record.text(item.item.kind().folder());
    record.text(item.item.path().as_str());
    record.text(details.title.as_str());
    record.text(details.slug.as_str());
    record.text(details.status.as_str());
    record.text(details.author.as_str());
    record.optional(written(dates.date()).as_deref());
    record.optional(written(dates.updated()).as_deref());
    record.optional(details.excerpt.as_ref().map(Excerpt::as_str));
    record.media(details.featured_image.as_slice());
    record.media(details.gallery.media());
    record.media(details.attachments.media());
    record.optional(details.template.as_ref().map(TemplateName::as_str));
    match &item.item {
        ContentItem::Post(post) => record.byte(u8::from(post.sticky())),
        ContentItem::Page(page) => record.optional(page.parent().map(ContentPath::as_str)),
    }
    match item.visible_from {
        VisibleFrom::Always => record.byte(ALWAYS),
        VisibleFrom::From(instant) => {
            record.byte(FROM);
            record.instant(instant);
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
    record.fields(&details.fields);
    record.length(item.terms.len());
    for term in &item.terms {
        record.text(term.taxonomy().as_str());
        record.text(term.path().as_str());
    }
    record.address(item.address.as_ref());
    record.length(item.media.len());
    for facts in &item.media {
        record.facts(facts);
    }
    record.text(&item.body);
    record.0
}

/// The item `bytes` holds, its kind one of `types` with the
/// shape the record gives (specs/013-custom-content-types research R11).
///
/// # Errors
///
/// [`IndexError::Damaged`] when `bytes` is not a whole record of a valid item of `types`.
pub fn decode_item(bytes: &[u8], types: &ContentTypes) -> Result<IndexedItem, IndexError> {
    let mut reader = Reader(bytes);
    if reader.byte()? != RECORD_VERSION {
        return Err(damaged("unknown record version"));
    }
    let declared = read_kind(&mut reader, types)?;
    let (kind, hierarchical) = (declared.kind(), declared.hierarchical());
    let path = ContentPath::new(reader.text()?).map_err(invalid)?;
    let title = ContentTitle::new(reader.text()?).map_err(invalid)?;
    let slug = Slug::new(reader.text()?).map_err(invalid)?;
    let status = ContentStatus::parse(reader.text()?).map_err(invalid)?;
    let author = IdentityName::new(reader.text()?).map_err(invalid)?;
    let date = reader.optional()?.map(content_date).transpose()?;
    let updated = reader.optional()?.map(content_date).transpose()?;
    let dates = Dates::new(date, updated).map_err(invalid)?;
    let excerpt = reader
        .optional()?
        .map(Excerpt::new)
        .transpose()
        .map_err(invalid)?;
    let featured_image = reader.media()?;
    if featured_image.len() > 1 {
        return Err(damaged("an item with more than one featured image"));
    }
    let gallery = Gallery::new(reader.media()?).map_err(invalid)?;
    let attachments = Attachments::new(reader.media()?).map_err(invalid)?;
    let template = reader.optional()?.map(TemplateName::new);
    let template = template.transpose().map_err(invalid)?;
    // The assignments come after the kind-specific part and the visibility; they are read into
    // `details` only once those are read, so `Post::new` and `Page::new` check the rest first.
    let details = Details {
        fields: domain::content::Fields::default(),
        title,
        slug,
        status,
        author,
        dates,
        excerpt,
        featured_image: featured_image.into_iter().next(),
        gallery,
        attachments,
        template,
        terms: Assignments::default(),
    };
    let item = if hierarchical {
        let parent = reader
            .optional()?
            .map(ContentPath::new)
            .transpose()
            .map_err(invalid)?;
        ContentItem::Page(Page::new(kind, path, details, parent).map_err(invalid)?)
    } else {
        let sticky = reader.flag()?;
        ContentItem::Post(Post::new(kind, path, details, sticky).map_err(invalid)?)
    };
    let visible_from = match reader.byte()? {
        ALWAYS => VisibleFrom::Always,
        FROM => reader.instant().map(VisibleFrom::From)?,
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
    let fields = reader.fields(declared, types)?;
    let item = item.with_terms(assignments).with_fields(fields);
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
    let address = reader.address()?;
    let media = (0..reader.length()?)
        .map(|_| reader.facts())
        .collect::<Result<Vec<_>, _>>()?;
    if !media.is_sorted_by(|a, b| a.path < b.path) {
        return Err(damaged("the files are not sorted, or repeated"));
    }
    let body = reader.text()?.to_owned();
    reader.end()?;
    Ok(IndexedItem {
        item,
        body,
        visible_from,
        terms,
        address,
        media,
    })
}

/// The type of the record `reader` is at: a type of `types`, of the shape the record gives.
fn read_kind<'t>(
    reader: &mut Reader<'_>,
    types: &'t ContentTypes,
) -> Result<&'t ContentType, IndexError> {
    let hierarchical = reader.flag()?;
    let declared = types
        .kind_of(reader.text()?)
        .and_then(|kind| types.get(kind))
        .ok_or_else(|| damaged("an item of a kind the site does not have"))?;
    (declared.hierarchical() == hierarchical)
        .then_some(declared)
        .ok_or_else(|| damaged("an item of the wrong shape for its kind"))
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
/// and of pages as eight each, then the commit and the time zone as texts; the declared content
/// types, each as its slug, name, and whether it is hierarchical; the number of items of each
/// declared kind that has any, as its slug and eight bytes; the default category; and the
/// declared taxonomies, each as its slug, name, whether it is hierarchical, and the folders of
/// the kinds it classifies.
///
/// ```
/// use application::index::{INDEX_SCHEMA_VERSION, IndexBuild, decode_build, encode_build};
/// use domain::configuration::TimeZoneName;
/// use domain::repository::CommitId;
///
/// let build = IndexBuild {
///     schema_version: INDEX_SCHEMA_VERSION,
///     program: application::index::PROGRAM.to_owned(),
///     commit: CommitId::from_bytes([1; 20]),
///     zone: TimeZoneName::utc(),
///     posts: 3,
///     pages: 2,
///     taxonomies: domain::content::Taxonomies::default(),
///     types: domain::content::ContentTypes::default(),
///     custom: std::collections::BTreeMap::new(),
///     permalinks: domain::address::Permalinks::default(),
///     redirects: domain::redirect::Redirects::default()
///         .digest(&domain::configuration::BaseAddress::parse("https://example.com/").unwrap()),
///     html: domain::html::PermittedHtml::built_in().digest(),
///     language: None,
///     components: domain::component::Components::NONE.digest(),
///     library: domain::media::Library::NONE
///         .digest(&domain::configuration::BaseAddress::parse("https://example.com/").unwrap()),
///     authors: domain::configuration::Fingerprint::of(b"ana"),
///     from_library: std::collections::BTreeMap::new(),
///     not_shown: application::index::UsesNotShown::default(),
///     former_page_bases: Vec::new(),
///     line: 1,
///     digest: domain::configuration::Fingerprint::of(b"items"),
/// };
/// assert_eq!(decode_build(&encode_build(&build)), Ok(build));
/// ```
#[must_use]
pub fn encode_build(build: &IndexBuild) -> Vec<u8> {
    let mut record = Record(build.schema_version.to_le_bytes().to_vec());
    record.text(&build.program);
    record.0.extend_from_slice(&build.posts.to_le_bytes());
    record.0.extend_from_slice(&build.pages.to_le_bytes());
    record.text(build.commit.as_str());
    record.text(build.zone.as_str());
    let types: Vec<&ContentType> = build.types.declared().collect();
    record.length(types.len());
    for declared in types {
        record.text(declared.kind().folder());
        record.text(declared.name().as_str());
        record.byte(u8::from(declared.hierarchical()));
        record.optional(declared.base().map(Segment::as_str));
        record.optional(declared.permalink().map(ToString::to_string).as_deref());
    }
    let with_fields: Vec<&ContentType> = build
        .types
        .iter()
        .filter(|declared| !declared.fields().is_empty())
        .collect();
    record.length(with_fields.len());
    for declared in with_fields {
        record.text(declared.kind().folder());
        record.length(declared.fields().len());
        for field in declared.fields() {
            record.field(field);
        }
    }
    record.length(build.custom.len());
    for (slug, count) in &build.custom {
        record.text(slug.as_str());
        record.0.extend_from_slice(&count.to_le_bytes());
    }
    let taxonomies = &build.taxonomies;
    record.optional(taxonomies.default_category().map(TermPath::as_str));
    let declared: Vec<&Taxonomy> = taxonomies.declared().collect();
    record.length(declared.len());
    for taxonomy in declared {
        record.text(taxonomy.slug().as_str());
        record.text(taxonomy.name().as_str());
        record.byte(u8::from(taxonomy.hierarchical()));
        record.length(taxonomy.kinds().len());
        for kind in taxonomy.kinds() {
            record.text(kind.folder());
        }
        record.optional(taxonomy.base().map(Segment::as_str));
    }
    let permalinks = &build.permalinks;
    record.text(&permalinks.posts.to_string());
    record.text(permalinks.category_base.as_str());
    record.text(permalinks.tag_base.as_str());
    record.text(permalinks.author_base.as_str());
    record.text(permalinks.page_base.as_str());
    record.optional(permalinks.date_base.as_ref().map(Segment::as_str));
    record.byte(permalinks.per_page.get());
    record.optional(permalinks.search.as_ref().map(Segment::as_str));
    record.optional(permalinks.feeds.as_ref().map(Segment::as_str));
    let front = permalinks.front.as_ref();
    let (page, posts) = (front.map(FrontPage::page), front.and_then(FrontPage::posts));
    record.optional(page.as_ref().map(|page| page.path().as_str()));
    record.optional(posts.as_ref().map(|page| page.path().as_str()));
    record.optional(build.language.as_ref().map(Language::as_str));
    record.0.extend_from_slice(build.redirects.as_bytes());
    record.0.extend_from_slice(build.html.as_bytes());
    record.0.extend_from_slice(build.components.as_bytes());
    record.0.extend_from_slice(build.library.as_bytes());
    record.0.extend_from_slice(build.authors.as_bytes());
    record.length(build.from_library.len());
    for (source, files) in &build.from_library {
        record.text(source.as_str());
        record.0.extend_from_slice(&files.to_le_bytes());
    }
    let not_shown = build.not_shown;
    for count in [not_shown.mistakes, not_shown.missing] {
        record.0.extend_from_slice(&count.to_le_bytes());
    }
    record.length(build.former_page_bases.len());
    for base in &build.former_page_bases {
        record.text(base.as_str());
    }
    record.0.extend_from_slice(&build.line.to_le_bytes());
    record.0.extend_from_slice(build.digest.as_bytes());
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
    let program = reader.text()?.to_owned();
    let posts = u64::from_le_bytes(reader.array()?);
    let pages = u64::from_le_bytes(reader.array()?);
    let commit = CommitId::parse(reader.text()?).map_err(invalid)?;
    let zone = TimeZoneName::parse(reader.text()?).map_err(invalid)?;
    let declared_types = reader.declared_types()?;
    let types = ContentTypes::new(declared_types).map_err(invalid)?;
    let fields = (0..reader.length()?)
        .map(|_| {
            let kind = types
                .kind_of(reader.text()?)
                .ok_or_else(|| damaged("fields of a kind the site does not have"))?;
            let fields = (0..reader.length()?)
                .map(|_| reader.field(&types))
                .collect::<Result<Vec<_>, IndexError>>()?;
            Ok((kind, fields))
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    let types = fields
        .into_iter()
        .try_fold(types, |types, (kind, fields)| {
            types.with_fields(kind, fields).map_err(invalid)
        })?;
    let custom = reader.custom_counts(&types)?;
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
            // A kind the types do not have is damage; no kind at all is refused by `Taxonomy`.
            let kinds = (0..reader.length()?)
                .map(|_| {
                    reader.text().and_then(|folder| {
                        types
                            .kind_of(folder)
                            .ok_or_else(|| damaged("a taxonomy of an unknown kind"))
                    })
                })
                .collect::<Result<BTreeSet<ContentKind>, _>>()?;
            let base = reader.segment()?;
            Taxonomy::new(slug, name, hierarchical, kinds)
                .map(|taxonomy| taxonomy.with_base(base))
                .map_err(invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let taxonomies = Taxonomies::new(declared, default_category).map_err(invalid)?;
    let permalinks = reader.permalinks()?;
    permalinks.check(&types, &taxonomies).map_err(invalid)?;
    let language = reader.optional()?;
    let language = language.map(Language::new).transpose().map_err(invalid)?;
    let redirects = Fingerprint::from_bytes(reader.array()?);
    let html = Fingerprint::from_bytes(reader.array()?);
    let components = Fingerprint::from_bytes(reader.array()?);
    let library = Fingerprint::from_bytes(reader.array()?);
    let authors = Fingerprint::from_bytes(reader.array()?);
    let from_library = reader.libraries()?;
    let not_shown = reader.uses_not_shown()?;
    let former_page_bases = reader.former_page_bases(&permalinks.page_base)?;
    let line = u64::from_le_bytes(reader.array()?);
    let digest = Fingerprint::from_bytes(reader.array()?);
    reader.end()?;
    Ok(IndexBuild {
        schema_version,
        program,
        commit,
        zone,
        posts,
        pages,
        taxonomies,
        types,
        custom,
        permalinks,
        language,
        redirects,
        html,
        components,
        library,
        authors,
        from_library,
        not_shown,
        former_page_bases,
        line,
        digest,
    })
}

/// `stored` as one record: the version byte, whether there is a moment from which it is right and
/// that moment, its HTML, its outline, each entry its level, its text, and its anchor
/// (specs/030-site-search research R17), then its components, each its tag, its values, and its places
/// (specs/036-content-components research R8).
///
/// ```
/// use application::index::{StoredContent, decode_content, encode_content};
/// use domain::html::{Anchor, OutlineEntry, RenderedContent};
///
/// let heading = OutlineEntry { level: 2, text: "Tea".to_owned(), anchor: Anchor::of("Tea") };
/// let html = "<h2 id=\"tea\">Tea</h2>".to_owned();
/// let content = RenderedContent { html, outline: vec![heading], uses: Vec::new() };
/// let stored = StoredContent { content, from: Some(jiff::Timestamp::UNIX_EPOCH) };
/// assert_eq!(decode_content(&encode_content(&stored)), Ok(stored));
/// ```
#[must_use]
pub fn encode_content(stored: &StoredContent) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    record.byte(u8::from(stored.from.is_some()));
    if let Some(from) = stored.from {
        record.instant(from);
    }
    record.text(&stored.content.html);
    record.length(stored.content.outline.len());
    for entry in &stored.content.outline {
        record.byte(entry.level);
        record.text(&entry.text);
        record.text(entry.anchor.as_str());
    }
    record.length(stored.content.uses.len());
    for one in &stored.content.uses {
        record.kept_use(one);
    }
    record.0
}

/// The content [`encode_content`] wrote.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write.
pub fn decode_content(bytes: &[u8]) -> Result<StoredContent, IndexError> {
    let mut reader = Reader(bytes);
    if reader.byte()? != RECORD_VERSION {
        return Err(damaged("unknown record version"));
    }
    let from = if reader.flag()? {
        Some(reader.instant()?)
    } else {
        None
    };
    let html = reader.text()?.to_owned();
    let outline = (0..reader.length()?)
        .map(|_| {
            let level = reader.byte()?;
            let text = reader.text()?.to_owned();
            let anchor = Anchor::written(reader.text()?);
            Ok(OutlineEntry {
                level,
                text,
                anchor,
            })
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    let uses = (0..reader.length()?)
        .map(|_| reader.kept_use())
        .collect::<Result<Vec<_>, IndexError>>()?;
    reader.end()?;
    let content = RenderedContent {
        html,
        outline,
        uses,
    };
    if !content.is_whole() {
        return Err(damaged("a component is in no place of its item"));
    }
    Ok(StoredContent { content, from })
}

/// `target`, as the addresses table stores it: the version byte, a tag byte, then an item's kind
/// and path, a term's taxonomy and path, or a listing's kind (specs/014-permalinks-url-resolution
/// research R4). Date and author archives are recognized by shape and never stored (research
/// R5); they are written as their tag alone, which [`decode_target`] refuses.
///
/// ```
/// use application::index::{decode_target, encode_target};
/// use domain::address::Target;
/// use domain::content::{ContentKind, ContentTypes};
///
/// let target = Target::Listing(ContentKind::Post);
/// assert_eq!(decode_target(&encode_target(&target), &ContentTypes::default()), Ok(target));
/// ```
#[must_use]
pub fn encode_target(target: &Target) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    record.target(target);
    record.0
}

/// The target [`encode_target`] wrote, of a kind of `types`.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write, a kind `types` does not have, or an
/// archive that is never stored.
pub fn decode_target(bytes: &[u8], types: &ContentTypes) -> Result<Target, IndexError> {
    let mut reader = Reader(bytes);
    if reader.byte()? != RECORD_VERSION {
        return Err(damaged("unknown record version"));
    }
    let target = reader.target(types)?;
    reader.end().map(|()| target)
}

/// The addresses that `target` had before, as one record: the version byte, the target, then each address with its
/// place in the line and its commit (specs/039-live-content-updates research R4).
///
/// ```
/// # use application::index::{FormerAddress, decode_former, encode_former};
/// # use domain::address::{Address, Target};
/// # use domain::content::{ContentKind, ContentTypes};
/// # use domain::repository::CommitId;
/// let target = Target::Listing(ContentKind::Post);
/// let left = FormerAddress {
///     address: Address::new(["news"])?,
///     place: 3,
///     since: CommitId::from_bytes([1; 20]),
/// };
/// let record = encode_former(&target, std::slice::from_ref(&left));
/// assert_eq!(decode_former(&record, &ContentTypes::default()), Ok((target, vec![left])));
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[must_use]
pub fn encode_former(target: &Target, former: &[FormerAddress]) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    record.target(target);
    record.length(former.len());
    for left in former {
        record.address(Some(&left.address));
        record.0.extend_from_slice(&left.place.to_le_bytes());
        record.text(left.since.as_str());
    }
    record.0
}

/// The target and the addresses that [`encode_former`] wrote, of a kind of `types`.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write, and a kind that `types` does not have.
pub fn decode_former(
    bytes: &[u8],
    types: &ContentTypes,
) -> Result<(Target, Vec<FormerAddress>), IndexError> {
    let mut reader = Reader(bytes);
    reader.version()?;
    let target = reader.target(types)?;
    let former = (0..reader.length()?)
        .map(|_| {
            let address = reader.given_address()?;
            let place = reader.array().map(u64::from_le_bytes)?;
            CommitId::parse(reader.text()?)
                .map(|since| FormerAddress {
                    address,
                    place,
                    since,
                })
                .map_err(invalid)
        })
        .collect::<Result<_, _>>()?;
    reader.end().map(|()| (target, former))
}

/// The `state` of the record `name`, as one record: the version byte, the name, a tag byte and what names it, the
/// digest of what is stored, and for an item what it was made from, as a presence byte, two digests, and the
/// number of mistakes (specs/039-live-content-updates research R3).
///
/// ```
/// # use application::index::{RecordName, RecordState, decode_state, encode_state};
/// # use domain::address::Target;
/// # use domain::configuration::Fingerprint;
/// # use domain::content::{ContentKind, ContentTypes};
/// let name = RecordName::Former(Target::Listing(ContentKind::Post));
/// let state = RecordState { stored: Fingerprint::of(b"a record"), item: None };
/// let read = decode_state(&encode_state(&name, &state), &ContentTypes::default());
/// assert_eq!(read, Ok((name, state)));
/// ```
#[must_use]
pub fn encode_state(name: &RecordName, state: &RecordState) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    record.name(name);
    record.0.extend_from_slice(state.stored.as_bytes());
    record.byte(u8::from(state.item.is_some()));
    if let Some(item) = &state.item {
        record.0.extend_from_slice(item.facts.as_bytes());
        record.0.extend_from_slice(item.shown.as_bytes());
        record.0.extend_from_slice(&item.mistakes.to_le_bytes());
        record.0.extend_from_slice(&item.used.missing.to_le_bytes());
        record.length(item.used.sources.len());
        for source in &item.used.sources {
            record.text(source.as_str());
        }
    }
    record.0
}

/// The name and the state that [`encode_state`] wrote, of kinds of `types`.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write, and a kind that `types` does not have.
pub fn decode_state(
    bytes: &[u8],
    types: &ContentTypes,
) -> Result<(RecordName, RecordState), IndexError> {
    let mut reader = Reader(bytes);
    reader.version()?;
    let name = reader.name(types)?;
    let stored = reader.array().map(Fingerprint::from_bytes)?;
    let item = if reader.flag()? {
        Some(ItemState {
            facts: reader.array().map(Fingerprint::from_bytes)?,
            shown: reader.array().map(Fingerprint::from_bytes)?,
            mistakes: reader.array().map(u64::from_le_bytes)?,
            used: Used {
                missing: reader.array().map(u64::from_le_bytes)?,
                sources: (0..reader.length()?)
                    .map(|_| LibraryName::new(reader.text()?).map_err(invalid))
                    .collect::<Result<_, _>>()?,
            },
        })
    } else {
        None
    };
    reader.end().map(|()| (name, RecordState { stored, item }))
}

/// `redirect` as one record: the version byte, its address, then the declared redirect from it,
/// if any, as a presence byte, its source, its destination (a tag byte, then an address and
/// whether it ends in `/`, or the text of a full one), and whether it is permanent and covers what
/// is below it; then its former holders, each a target and a commit (specs/015-redirects research
/// R7).
///
/// ```
/// use application::index::{decode_redirect, encode_redirect};
/// use domain::address::{Address, Target};
/// use domain::content::{ContentKind, ContentTypes};
/// use domain::redirect::{Holder, StoredRedirect};
/// use domain::repository::CommitId;
///
/// let holder = Holder {
///     target: Target::Listing(ContentKind::Post),
///     since: CommitId::from_bytes([1; 20]),
/// };
/// let redirect = StoredRedirect::new(Address::new(["news"])?, None, vec![holder])?;
/// let record = encode_redirect(&redirect);
/// assert_eq!(decode_redirect(&record, &ContentTypes::default()), Ok(redirect));
/// # Ok::<(), domain::configuration::InvalidValue>(())
/// ```
#[must_use]
pub fn encode_redirect(redirect: &StoredRedirect) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    record.address(Some(redirect.address()));
    record.byte(u8::from(redirect.declared().is_some()));
    if let Some(declared) = redirect.declared() {
        record.address(Some(declared.from()));
        match declared.to() {
            Destination::Site { address, slash } => {
                record.byte(SITE);
                record.address(Some(address));
                record.byte(u8::from(*slash));
            }
            Destination::Elsewhere(address) => {
                record.byte(ELSEWHERE);
                record.text(address);
            }
        }
        record.byte(u8::from(declared.permanent()));
        record.byte(u8::from(declared.below()));
    }
    record.length(redirect.holders().len());
    for holder in redirect.holders() {
        record.target(&holder.target);
        record.text(holder.since.as_str());
    }
    record.0
}

/// The redirect [`encode_redirect`] wrote, with former holders of kinds of `types`.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write.
pub fn decode_redirect(bytes: &[u8], types: &ContentTypes) -> Result<StoredRedirect, IndexError> {
    let mut reader = Reader(bytes);
    if reader.byte()? != RECORD_VERSION {
        return Err(damaged("unknown record version"));
    }
    let address = reader.given_address()?;
    let declared = if reader.flag()? {
        Some(reader.declared()?)
    } else {
        None
    };
    let holders = (0..reader.length()?)
        .map(|_| {
            let target = reader.target(types)?;
            CommitId::parse(reader.text()?)
                .map(|since| Holder { target, since })
                .map_err(invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    reader
        .end()
        .and_then(|()| StoredRedirect::new(address, declared, holders).map_err(invalid))
}

/// `term` as one record: the version byte, its taxonomy, path, name, and optional description as
/// texts, a byte saying whether it is defined, its numbers of posts and pages as eight
/// little-endian bytes each, the number of items of each declared kind that has any, as its
/// slug and eight bytes, and the address of its archive.
///
/// ```
/// use application::index::{IndexedTerm, decode_term, encode_term};
/// use domain::content::{TaxonomySlug, Term, TermId, TermPath};
///
/// let term = IndexedTerm {
///     term: Term::undefined(TermId::new(TaxonomySlug::tags(), TermPath::new("rust")?)),
///     posts: 3,
///     pages: 0,
///     custom: std::collections::BTreeMap::new(),
///     address: domain::address::Address::new(["tag", "rust"])?,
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
    record.length(term.custom.len());
    for (slug, count) in &term.custom {
        record.text(slug.as_str());
        record.0.extend_from_slice(&count.to_le_bytes());
    }
    record.address(Some(&term.address));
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
    let custom = (0..reader.length()?)
        .map(|_| {
            let slug = TypeSlug::new(reader.text()?).map_err(invalid)?;
            Ok((slug, u64::from_le_bytes(reader.array()?)))
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    if !custom.is_sorted_by(|a, b| a.0 < b.0) {
        return Err(damaged("the counts of kinds are not sorted, or repeated"));
    }
    let address = reader
        .address()?
        .ok_or_else(|| damaged("a term without an address"))?;
    reader.end()?;
    Ok(IndexedTerm {
        term,
        posts,
        pages,
        custom: custom.into_iter().collect(),
        address,
    })
}

/// Custom fields as an item's record holds them (research R11): their count, then each name and
/// value by name. Index adapters store them with an item's rows in other tables, such as those of
/// queryable fields (research R8).
///
/// ```
/// use application::index::{decode_fields, encode_fields};
/// use domain::configuration::TimeZoneName;
/// use domain::content::{ContentKind, ContentTypes, Fields};
///
/// let types = ContentTypes::default();
/// let posts = types.get(ContentKind::Post).unwrap();
/// let bytes = encode_fields(&Fields::default());
/// assert_eq!(decode_fields(&bytes, posts, &types), Ok(Fields::default()));
/// ```
#[must_use]
pub fn encode_fields(fields: &Fields) -> Vec<u8> {
    let mut record = Record(Vec::new());
    record.fields(fields);
    record.0
}

/// The fields [`encode_fields`] wrote, of an item of `declared`, one of `types`.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write, a field `declared` does not have, or a
/// value its declaration refuses.
pub fn decode_fields(
    bytes: &[u8],
    declared: &ContentType,
    types: &ContentTypes,
) -> Result<Fields, IndexError> {
    let mut reader = Reader(bytes);
    let fields = reader.fields(declared, types)?;
    reader.end().map(|()| fields)
}

fn content_date(text: &str) -> Result<ContentDate, IndexError> {
    ContentDate::parse(text).map_err(invalid)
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

/// The record of a file of the sitemap: the fingerprint of its text, then how long that is. The text is stored
/// apart, in pieces.
///
/// ```
/// # use application::discovery::StoredFile;
/// # use application::index::{decode_sitemap_file, encode_sitemap_file};
/// # use domain::configuration::Fingerprint;
/// let file = StoredFile {
///     tag: Fingerprint::of(b"<urlset/>"),
///     length: 9,
/// };
/// assert_eq!(decode_sitemap_file(&encode_sitemap_file(&file)), Ok(file));
/// ```
#[must_use]
pub fn encode_sitemap_file(file: &StoredFile) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    record.0.extend_from_slice(file.tag.as_bytes());
    record.0.extend_from_slice(&file.length.to_le_bytes());
    record.0
}

/// The file that [`encode_sitemap_file`] wrote.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write.
pub fn decode_sitemap_file(bytes: &[u8]) -> Result<StoredFile, IndexError> {
    let mut reader = Reader(bytes);
    reader.version()?;
    let tag = Fingerprint::from_bytes(reader.array()?);
    let length = u64::from_le_bytes(reader.array()?);
    reader.end().map(|()| StoredFile { tag, length })
}

/// The record of what a sitemap was made from.
///
/// ```
/// # use application::discovery::Made;
/// # use application::index::{decode_made, encode_made};
/// # use domain::configuration::Fingerprint;
/// let made = Made {
///     key: Fingerprint::of(b"a site"),
///     at: jiff::Timestamp::UNIX_EPOCH,
///     until: None,
///     entries: 3,
///     without: Vec::new(),
/// };
/// assert_eq!(decode_made(&encode_made(&made)), Ok(made));
/// ```
#[must_use]
pub fn encode_made(made: &Made) -> Vec<u8> {
    let mut record = Record(vec![RECORD_VERSION]);
    record.0.extend_from_slice(made.key.as_bytes());
    record.instant(made.at);
    record.byte(u8::from(made.until.is_some()));
    if let Some(until) = made.until {
        record.instant(until);
    }
    record.0.extend_from_slice(&made.entries.to_le_bytes());
    record.length(made.without.len());
    for (extension, reason) in &made.without {
        record.text(&extension.to_string());
        record.text(reason);
    }
    record.0
}

/// What [`encode_made`] wrote.
///
/// # Errors
///
/// [`IndexError::Damaged`] for bytes it did not write.
pub fn decode_made(bytes: &[u8]) -> Result<Made, IndexError> {
    let mut reader = Reader(bytes);
    reader.version()?;
    let key = Fingerprint::from_bytes(reader.array()?);
    let at = reader.instant()?;
    let until = reader.flag()?.then(|| reader.instant()).transpose()?;
    let entries = u64::from_le_bytes(reader.array()?);
    let without = (0..reader.length()?)
        .map(|_| {
            let extension = ExtensionId::parse(reader.text()?).map_err(invalid)?;
            Ok((extension, reader.text()?.to_owned()))
        })
        .collect::<Result<Vec<_>, IndexError>>()?;
    reader.end().map(|()| Made {
        key,
        at,
        until,
        entries,
        without,
    })
}

impl Record {
    /// `fields`: their count, then each name and value, by name.
    fn fields(&mut self, fields: &Fields) {
        self.length(fields.len());
        for (name, value) in fields.iter() {
            self.text(name.as_str());
            self.value(value);
        }
    }

    fn byte(&mut self, byte: u8) {
        self.0.push(byte);
    }

    /// `instant`, as a count of nanoseconds.
    fn instant(&mut self, instant: Timestamp) {
        self.0
            .extend_from_slice(&instant.as_nanosecond().to_le_bytes());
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

    fn address(&mut self, address: Option<&Address>) {
        match address {
            Some(address) => {
                self.byte(1);
                self.length(address.segments().len());
                address
                    .segments()
                    .iter()
                    .for_each(|segment| self.text(segment));
            }
            None => self.byte(0),
        }
    }

    /// `name`: its tag, then what names the record.
    fn name(&mut self, name: &RecordName) {
        match name {
            RecordName::Item(id) => {
                self.byte(ITEM);
                self.id(id);
            }
            RecordName::Term(id) => {
                self.byte(TERM);
                self.text(id.taxonomy().as_str());
                self.text(id.path().as_str());
            }
            RecordName::Former(target) => {
                self.byte(FORMER);
                self.target(target);
            }
            RecordName::Pattern(name) => {
                self.byte(PATTERN);
                self.text(name.as_str());
            }
            RecordName::Address(key) => {
                self.byte(ADDRESS);
                self.text(key.as_str());
            }
            RecordName::Redirect(key) => {
                self.byte(REDIRECT);
                self.text(key.as_str());
            }
        }
    }

    /// `id`: the folder of its kind, then its path.
    fn id(&mut self, id: &ContentId) {
        self.text(id.kind().folder());
        self.text(id.path().as_str());
    }

    /// `target`: its tag, then what names it.
    fn target(&mut self, target: &Target) {
        match target {
            Target::Item(id) => {
                self.byte(ITEM);
                self.id(id);
            }
            Target::Term(id) => {
                self.byte(TERM);
                self.text(id.taxonomy().as_str());
                self.text(id.path().as_str());
            }
            Target::Listing(kind) => {
                self.byte(LISTING);
                self.text(kind.folder());
            }
            Target::Date { .. } | Target::Author { .. } | Target::Search | Target::Feed(_) => {
                self.byte(SHAPED);
            }
        }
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

    /// A custom field value: its tag, then the value; a decimal as the bits of its `f64`, a date
    /// as written.
    fn value(&mut self, value: &FieldValue) {
        match value {
            FieldValue::Integer(number) => {
                self.byte(INTEGER);
                self.0.extend_from_slice(&number.to_le_bytes());
            }
            FieldValue::Decimal(number) => {
                self.byte(DECIMAL);
                self.0
                    .extend_from_slice(&number.get().to_bits().to_le_bytes());
            }
            FieldValue::Boolean(value) => {
                self.byte(BOOLEAN);
                self.byte(u8::from(*value));
            }
            FieldValue::Date(date) => {
                self.byte(DATE);
                self.text(&date.to_string());
            }
            FieldValue::Media(medium) => self.medium(medium),
            FieldValue::List(values) => {
                self.byte(LIST);
                self.length(values.len());
                for value in values {
                    self.value(value);
                }
            }
            other => {
                self.byte(TEXT);
                self.text(&other.to_string());
            }
        }
    }

    /// What is known of a file in `media/`: its path, its size, and its width and height, if they are known.
    fn facts(&mut self, facts: &LocalFacts) {
        self.text(facts.path.as_str());
        self.0.extend_from_slice(&facts.bytes.to_le_bytes());
        self.byte(u8::from(facts.pixels.is_some()));
        if let Some(pixels) = facts.pixels {
            for side in [pixels.width(), pixels.height()] {
                self.0.extend_from_slice(&side.to_le_bytes());
            }
        }
    }

    /// `media`: their count, then each.
    fn media(&mut self, media: &[Medium]) {
        self.length(media.len());
        for medium in media {
            self.medium(medium);
        }
    }

    /// A medium as the table that front matter can have: its keys, each with its value.
    fn medium(&mut self, medium: &Medium) {
        let reference = medium.reference().to_string();
        let texts = [
            ("file", Some(reference.as_str())),
            ("alt", medium.alt().text()),
            ("caption", medium.caption().map(MediaText::as_str)),
            ("name", medium.name().map(ContentTitle::as_str)),
        ];
        let texts = texts
            .into_iter()
            .filter_map(|(key, text)| Some((key, text?)));
        let texts: Vec<_> = texts.collect();
        let decorative = *medium.alt() == Alt::Decorative;
        let sizes = [("width", medium.width()), ("height", medium.height())];
        let sizes = sizes
            .into_iter()
            .filter_map(|(key, size)| Some((key, size?)));
        let sizes: Vec<_> = sizes.collect();
        self.byte(TABLE);
        self.length(texts.len() + usize::from(decorative) + sizes.len());
        for (key, text) in texts {
            self.text(key);
            self.byte(TEXT);
            self.text(text);
        }
        if decorative {
            self.text("decorative");
            self.value(&FieldValue::Boolean(true));
        }
        for (key, size) in sizes {
            self.text(key);
            self.value(&FieldValue::Integer(size.into()));
        }
    }

    /// A component in the HTML of an item: its tag, its values by their names, and the bytes that it and its inside
    /// take.
    fn kept_use(&mut self, one: &KeptUse) {
        self.text(one.tag.as_str());
        self.length(one.values.len());
        for (name, value) in &one.values {
            self.text(name);
            match value {
                Shown::Integer(number) => self.value(&FieldValue::Integer(*number)),
                Shown::Decimal(number) => {
                    self.byte(DECIMAL);
                    self.0
                        .extend_from_slice(&number.get().to_bits().to_le_bytes());
                }
                Shown::Bool(value) => self.value(&FieldValue::Boolean(*value)),
                // Every other value of a component is text.
                other => {
                    self.byte(TEXT);
                    self.text(other.written().unwrap_or_default());
                }
            }
        }
        self.length(one.whole.start);
        self.length(one.whole.end);
        self.byte(u8::from(one.inside.is_some()));
        if let Some(inside) = &one.inside {
            self.length(inside.start);
            self.length(inside.end);
        }
    }

    /// An optional custom field value, after a byte saying whether it is present.
    fn optional_value(&mut self, value: Option<&FieldValue>) {
        self.byte(u8::from(value.is_some()));
        if let Some(value) = value {
            self.value(value);
        }
    }

    /// An optional count, after a byte saying whether it is present, as eight bytes.
    fn optional_count(&mut self, count: Option<usize>) {
        self.byte(u8::from(count.is_some()));
        if let Some(count) = count {
            let count = u64::try_from(count).unwrap_or(u64::MAX);
            self.0.extend_from_slice(&count.to_le_bytes());
        }
    }

    /// A field declaration: its name and type, its flags, label, and default, then its rules.
    fn field(&mut self, field: &FieldDeclaration) {
        let options = field.options();
        let rules = &options.rules;
        self.text(field.name().as_str());
        self.text(field.field_type().as_str());
        for flag in [
            options.list,
            options.required,
            options.queryable,
            options.searchable,
        ] {
            self.byte(u8::from(flag));
        }
        self.optional(options.label.as_ref().map(TermName::as_str));
        self.optional_value(options.default.as_ref());
        let counts = [
            rules.min_length,
            rules.max_length,
            rules.min_count,
            rules.max_count,
        ];
        for count in counts {
            self.optional_count(count);
        }
        self.optional_value(rules.min.as_ref());
        self.optional_value(rules.max.as_ref());
        self.length(rules.values.len());
        for value in &rules.values {
            self.text(value);
        }
        self.length(rules.kinds.len());
        for kind in &rules.kinds {
            self.text(kind.folder());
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

    /// Reads the version of the record, which is the present one.
    fn version(&mut self) -> Result<(), IndexError> {
        if self.byte()? == RECORD_VERSION {
            Ok(())
        } else {
            Err(damaged("unknown record version"))
        }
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

    /// An instant [`Record::instant`] wrote.
    fn instant(&mut self) -> Result<Timestamp, IndexError> {
        self.array()
            .map(i128::from_le_bytes)
            .and_then(|nanoseconds| Timestamp::from_nanosecond(nanoseconds).map_err(invalid))
    }

    fn length(&mut self) -> Result<u32, IndexError> {
        self.array().map(u32::from_le_bytes)
    }

    /// How many items there are of each kind of `types` that has any.
    fn custom_counts(
        &mut self,
        types: &ContentTypes,
    ) -> Result<BTreeMap<TypeSlug, u64>, IndexError> {
        let custom = (0..self.length()?)
            .map(|_| {
                let slug = TypeSlug::new(self.text()?).map_err(invalid)?;
                let count = u64::from_le_bytes(self.array()?);
                Ok((slug, count))
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        let counted = custom.len();
        let custom: BTreeMap<TypeSlug, u64> = custom.into_iter().collect();
        if custom.len() < counted
            || custom
                .keys()
                .any(|slug| types.get(ContentKind::Custom(*slug)).is_none())
        {
            return Err(damaged(
                "the counts of kinds are repeated or of unknown kinds",
            ));
        }
        Ok(custom)
    }

    /// In how many files each source of media is used.
    fn libraries(&mut self) -> Result<BTreeMap<LibraryName, u64>, IndexError> {
        let mut found = BTreeMap::new();
        for _ in 0..self.length()? {
            let source = LibraryName::new(self.text()?).map_err(invalid)?;
            let files = u64::from_le_bytes(self.array()?);
            if found.insert(source, files).is_some() {
                return Err(damaged("a source of media is repeated"));
            }
        }
        Ok(found)
    }

    fn uses_not_shown(&mut self) -> Result<UsesNotShown, IndexError> {
        let mut count = || self.array().map(u64::from_le_bytes);
        Ok(UsesNotShown {
            mistakes: count()?,
            missing: count()?,
        })
    }

    /// A component [`Record::kept_use`] wrote.
    fn kept_use(&mut self) -> Result<KeptUse, IndexError> {
        let tag = self.text()?;
        let tag = ComponentTag::parse(tag).filter(|parsed| parsed.as_str() == tag);
        let tag = tag.ok_or_else(|| damaged("a component without a tag"))?;
        let values = (0..self.length()?)
            .map(|_| {
                let name = self.text()?.to_owned();
                let value = match self.byte()? {
                    TEXT => Shown::text(self.text()?),
                    INTEGER => Shown::Integer(i64::from_le_bytes(self.array()?)),
                    DECIMAL => {
                        let number = f64::from_bits(u64::from_le_bytes(self.array()?));
                        Shown::Decimal(Decimal::new(number).map_err(invalid)?)
                    }
                    BOOLEAN => Shown::Bool(self.flag()?),
                    _ => return Err(damaged("a component has a value of no type")),
                };
                Ok((name, value))
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        let given = values.len();
        let values: BTreeMap<_, _> = values.into_iter().collect();
        if values.len() < given {
            return Err(damaged("a component has a value twice"));
        }
        let whole = self.range()?;
        let inside = if self.flag()? {
            Some(self.range()?)
        } else {
            None
        };
        Ok(KeptUse {
            tag,
            values,
            whole,
            inside,
        })
    }

    /// The bytes from one place to another.
    fn range(&mut self) -> Result<std::ops::Range<usize>, IndexError> {
        let mut place = || {
            self.length()
                .map(|at| usize::try_from(at).unwrap_or(usize::MAX))
        };
        Ok(place()?..place()?)
    }

    /// The declared content types of a build record, each with its base and structure.
    fn declared_types(&mut self) -> Result<Vec<ContentType>, IndexError> {
        (0..self.length()?)
            .map(|_| {
                let kind = TypeSlug::new(self.text()?)
                    .map(ContentKind::Custom)
                    .map_err(invalid)?;
                let name = TermName::new(self.text()?).map_err(invalid)?;
                let declared = ContentType::new(kind, name, self.flag()?);
                let base = self.segment()?;
                let permalink = self.optional().and_then(|written| {
                    written.map(Structure::parse).transpose().map_err(invalid)
                })?;
                declared.with_address(base, permalink).map_err(invalid)
            })
            .collect::<Result<Vec<_>, IndexError>>()
    }

    fn permalinks(&mut self) -> Result<Permalinks, IndexError> {
        let posts = Structure::parse(self.text()?).map_err(invalid)?;
        let category_base = self.base()?;
        let tag_base = self.base()?;
        let author_base = self.base()?;
        let page_base = self.base()?;
        let date_base = self.segment()?;
        let per_page = PerPage::new(u64::from(self.byte()?)).map_err(invalid)?;
        let search = self.segment()?;
        let feeds = self.segment()?;
        let front = self.front()?;
        Ok(Permalinks {
            posts,
            category_base,
            tag_base,
            author_base,
            page_base,
            date_base,
            per_page,
            search,
            feeds,
            front,
        })
    }

    /// The front page, whose two pages are never the same.
    fn front(&mut self) -> Result<Option<FrontPage>, IndexError> {
        let mut path = || {
            let path = self.optional()?.map(ContentPath::new);
            path.transpose().map_err(invalid)
        };
        let (page, posts) = (path()?, path()?);
        page.map(|page| {
            FrontPage::new(page, posts).ok_or_else(|| damaged("a page is at two addresses"))
        })
        .transpose()
    }

    /// A base that must be given.
    fn base(&mut self) -> Result<Segment, IndexError> {
        self.text()
            .and_then(|text| Segment::new(text).map_err(invalid))
    }

    fn segment(&mut self) -> Result<Option<Segment>, IndexError> {
        self.optional()?
            .map(Segment::new)
            .transpose()
            .map_err(invalid)
    }

    fn address(&mut self) -> Result<Option<Address>, IndexError> {
        if self.flag()? {
            let segments = (0..self.length()?)
                .map(|_| self.text())
                .collect::<Result<Vec<_>, _>>()?;
            Address::new(segments).map(Some).map_err(invalid)
        } else {
            Ok(None)
        }
    }

    /// An address that must be there.
    fn given_address(&mut self) -> Result<Address, IndexError> {
        self.address()
            .and_then(|address| address.ok_or_else(|| damaged("an address is missing")))
    }

    /// What [`Record::id`] wrote, of a kind of `types`.
    fn id(&mut self, types: &ContentTypes) -> Result<ContentId, IndexError> {
        let of = self.kind(types)?;
        ContentPath::new(self.text()?)
            .map(|path| ContentId::new(of, path))
            .map_err(invalid)
    }

    /// The taxonomy and the path of a term.
    fn term_id(&mut self) -> Result<TermId, IndexError> {
        let taxonomy = TaxonomySlug::new(self.text()?).map_err(invalid)?;
        TermPath::new(self.text()?)
            .map(|path| TermId::new(taxonomy, path))
            .map_err(invalid)
    }

    /// The name of a pattern.
    fn pattern(&mut self) -> Result<PatternName, IndexError> {
        self.text()
            .and_then(|name| PatternName::new(name).map_err(invalid))
    }

    /// What [`Record::name`] wrote.
    fn name(&mut self, types: &ContentTypes) -> Result<RecordName, IndexError> {
        match self.byte()? {
            ITEM => self.id(types).map(RecordName::Item),
            TERM => self.term_id().map(RecordName::Term),
            FORMER => self.target(types).map(RecordName::Former),
            PATTERN => self.pattern().map(RecordName::Pattern),
            ADDRESS => self
                .text()
                .map(|key| RecordName::Address(AddressKey::stored(key))),
            REDIRECT => self
                .text()
                .map(|key| RecordName::Redirect(AddressKey::stored(key))),
            _ => Err(damaged("the state of an unknown record")),
        }
    }

    /// A target [`Record::target`] wrote, of a kind of `types`.
    fn target(&mut self, types: &ContentTypes) -> Result<Target, IndexError> {
        match self.byte()? {
            ITEM => self.id(types).map(Target::Item),
            TERM => self.term_id().map(Target::Term),
            LISTING => self.kind(types).map(Target::Listing),
            _ => Err(damaged("an address of something never stored")),
        }
    }

    /// The declared redirect of a redirect's record.
    fn declared(&mut self) -> Result<Declared, IndexError> {
        let from = self.given_address()?;
        let to = match self.byte()? {
            SITE => Destination::Site {
                address: self.given_address()?,
                slash: self.flag()?,
            },
            ELSEWHERE => Destination::elsewhere(self.text()?).map_err(invalid)?,
            _ => return Err(damaged("a redirect to nowhere")),
        };
        let permanent = self.flag()?;
        Declared::new(from, to, permanent, self.flag()?).map_err(invalid)
    }

    /// The former page bases of a build record: none twice, and not the `present` one.
    fn former_page_bases(&mut self, present: &Segment) -> Result<Vec<Segment>, IndexError> {
        let bases = (0..self.length()?)
            .map(|_| self.base())
            .collect::<Result<Vec<_>, _>>()?;
        let distinct: BTreeSet<&str> = bases.iter().chain([present]).map(Segment::as_str).collect();
        if distinct.len() == bases.len() + 1 {
            Ok(bases)
        } else {
            Err(damaged("a former page base is repeated or the present one"))
        }
    }

    fn kind(&mut self, types: &ContentTypes) -> Result<ContentKind, IndexError> {
        self.text().and_then(|folder| {
            types
                .kind_of(folder)
                .ok_or_else(|| damaged("an address of a kind the site does not have"))
        })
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

    /// The value a custom field value written by [`Record::value`] gives when read.
    fn value(&mut self) -> Result<Value, IndexError> {
        match self.byte()? {
            TEXT => self.text().map(|text| Value::String(text.to_owned())),
            INTEGER => self
                .array()
                .map(|bytes| Value::Integer(i64::from_le_bytes(bytes))),
            DECIMAL => self
                .array()
                .map(|bytes| Value::Float(f64::from_bits(u64::from_le_bytes(bytes)))),
            BOOLEAN => self.flag().map(Value::Boolean),
            DATE => self.text().map(|text| Value::DateTime(text.to_owned())),
            LIST => (0..self.length()?)
                .map(|_| {
                    self.value().map(|value| Node {
                        position: Position::new(1, 1),
                        value,
                    })
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            TABLE => (0..self.length()?)
                .map(|_| {
                    let position = Position::new(1, 1);
                    let name = self.text()?.to_owned();
                    let value = self.value()?;
                    Ok((Key { name, position }, Node { position, value }))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Table),
            _ => Err(damaged("an unknown kind of field value")),
        }
    }

    /// What [`Record::facts`] wrote.
    fn facts(&mut self) -> Result<LocalFacts, IndexError> {
        let path = RepositoryPath::new(self.text()?).map_err(invalid)?;
        let bytes = u64::from_le_bytes(self.array()?);
        let pixels = if self.flag()? {
            let mut side = || self.array().map(|side| u64::from(u16::from_le_bytes(side)));
            let pixels = PictureSize::new(side()?, side()?);
            Some(pixels.ok_or_else(|| damaged("a picture without a width or height"))?)
        } else {
            None
        };
        Ok(LocalFacts {
            path,
            bytes,
            pixels,
        })
    }

    /// The media [`Record::media`] wrote.
    fn media(&mut self) -> Result<Vec<Medium>, IndexError> {
        (0..self.length()?)
            .map(|_| {
                let node = Node {
                    position: Position::new(1, 1),
                    value: self.value()?,
                };
                Medium::read(&written(&node))
                    .map_err(|_| damaged("a record holds an invalid medium"))
            })
            .collect()
    }

    /// A value of a field of `field_type`, a list when `list`, under `rules`.
    fn field_value(
        &mut self,
        field_type: FieldType,
        list: bool,
        types: &ContentTypes,
    ) -> Result<FieldValue, IndexError> {
        let node = Node {
            position: Position::new(1, 1),
            value: self.value()?,
        };
        field_value(&node, field_type, list, types)
            .ok()
            .flatten()
            .ok_or_else(|| damaged("a field value its type refuses"))
    }

    /// An optional value of a field of `field_type` under `rules`.
    fn optional_value(
        &mut self,
        field_type: FieldType,
        list: bool,
        types: &ContentTypes,
    ) -> Result<Option<FieldValue>, IndexError> {
        if self.flag()? {
            self.field_value(field_type, list, types).map(Some)
        } else {
            Ok(None)
        }
    }

    /// The custom fields of an item of `declared`, by name, each checked against its
    /// declaration, under `rules`.
    fn fields(
        &mut self,
        declared: &ContentType,
        types: &ContentTypes,
    ) -> Result<Fields, IndexError> {
        let fields = (0..self.length()?)
            .map(|_| {
                let name = FieldName::new(self.text()?).map_err(invalid)?;
                let field = declared
                    .field(&name)
                    .ok_or_else(|| damaged("a field its kind does not declare"))?;
                let value = self.field_value(field.field_type(), field.options().list, types)?;
                field
                    .check(&value)
                    .map_err(|_| damaged("a field value its declaration refuses"))?;
                Ok((name, value))
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        if fields.is_sorted_by(|a, b| a.0 < b.0) {
            Ok(fields.into_iter().collect())
        } else {
            Err(damaged("the fields are not sorted, or repeated"))
        }
    }

    /// An optional count written by [`Record::optional_count`].
    fn optional_count(&mut self) -> Result<Option<usize>, IndexError> {
        if self.flag()? {
            self.array()
                .map(|bytes| Some(usize::try_from(u64::from_le_bytes(bytes)).unwrap_or(usize::MAX)))
        } else {
            Ok(None)
        }
    }

    /// A field declaration written by [`Record::field`], its values under `rules`.
    fn field(&mut self, types: &ContentTypes) -> Result<FieldDeclaration, IndexError> {
        let name = FieldName::new(self.text()?).map_err(invalid)?;
        let field_type =
            FieldType::parse(self.text()?).ok_or_else(|| damaged("an unknown field type"))?;
        let (list, required) = (self.flag()?, self.flag()?);
        let (queryable, searchable) = (self.flag()?, self.flag()?);
        let label = self
            .optional()?
            .map(TermName::new)
            .transpose()
            .map_err(invalid)?;
        let default = self.optional_value(field_type, list, types)?;
        let min_length = self.optional_count()?;
        let max_length = self.optional_count()?;
        let min_count = self.optional_count()?;
        let max_count = self.optional_count()?;
        let min = self.optional_value(field_type, false, types)?;
        let max = self.optional_value(field_type, false, types)?;
        let values = (0..self.length()?)
            .map(|_| self.text().map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()?;
        let kinds = (0..self.length()?)
            .map(|_| {
                self.text().and_then(|folder| {
                    types
                        .kind_of(folder)
                        .ok_or_else(|| damaged("a reference to a kind the site does not have"))
                })
            })
            .collect::<Result<BTreeSet<_>, _>>()?;
        let rules = FieldRules {
            min_length,
            max_length,
            min,
            max,
            values,
            kinds,
            min_count,
            max_count,
        };
        let options = FieldOptions {
            list,
            required,
            default,
            rules,
            queryable,
            searchable,
            label,
        };
        FieldDeclaration::new(name, field_type, options).map_err(invalid)
    }
}

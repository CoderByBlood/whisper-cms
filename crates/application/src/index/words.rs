//! The words by which an item is found (specs/030-site-search FR-002).

use std::collections::{BTreeMap, BTreeSet};

use domain::content::{
    ContentItem, ContentTitle, ContentType, ContentTypes, Excerpt, FieldValue, TermId, TermPath,
    TermSet,
};
use domain::media::MediaText;
use domain::search::{ItemWords, Place, Vocabulary};

/// The name of each term and of those above it, with their identities. They are found once for each term, as many items
/// have the same.
pub(super) struct TermNames<'a>(BTreeMap<&'a TermId, Vec<(&'a TermId, &'a str)>>);

impl<'a> TermNames<'a> {
    /// Those of `ids`, which are of `terms`.
    pub(super) fn new(terms: &'a TermSet, ids: impl IntoIterator<Item = &'a TermId>) -> Self {
        let named = |id: &'a TermId| {
            let above = id.path().with_ancestors().map(TermPath::of_ancestor);
            let above = above.map(|path| TermId::new(id.taxonomy().clone(), path));
            let terms = above.filter_map(|id| terms.term(&id));
            let names = terms.map(|term| (term.id(), term.name().as_str()));
            (id, names.collect())
        };
        Self(ids.into_iter().map(named).collect())
    }

    /// The names of the terms `ids`, and of those above them, each once.
    pub(super) fn of(&self, ids: &[TermId]) -> Vec<&'a str> {
        let named = ids.iter().filter_map(|id| self.0.get(id)).flatten();
        let named: BTreeSet<(&TermId, &str)> = named.copied().collect();
        named.into_iter().map(|(_, name)| name).collect()
    }
}

/// What the words of an item are read from, besides the item.
pub(super) struct Texts<'a> {
    pub(super) types: &'a ContentTypes,
}

impl Texts<'_> {
    /// The words of `item`, whose body has the text `body`: of its title, of its excerpt and the
    /// `names` of its terms and of those above them, and of its body, the texts of its media, and searchable fields.
    pub(super) fn words(
        &self,
        vocabulary: &mut Vocabulary,
        item: &ContentItem,
        names: &[&str],
        body: &str,
    ) -> ItemWords {
        let details = item.details();
        let excerpt = details.excerpt.as_ref().map(Excerpt::as_str);
        let summary = excerpt.into_iter().chain(names.iter().copied());
        let declared = self.types.get(item.kind());
        let values = declared.map(|declared| declared.complete(&details.fields));
        let fields = declared
            .into_iter()
            .flat_map(ContentType::fields)
            .filter(|field| field.options().searchable)
            .filter_map(|field| values.as_ref().and_then(|values| values.get(field.name())))
            .flat_map(FieldValue::words);
        let pictures = { details.featured_image.iter() }.chain(details.gallery.media());
        let pictures = pictures.flat_map(|picture| {
            let caption = picture.caption().map(MediaText::as_str);
            [picture.alt().text(), caption].into_iter().flatten()
        });
        let files = details.attachments.media().iter().flat_map(|file| {
            let name = file.name().map(ContentTitle::as_str);
            let caption = file.caption().map(MediaText::as_str);
            [name, caption].into_iter().flatten()
        });
        vocabulary.item(
            [(Place::Title, details.title.as_str())]
                .into_iter()
                .chain(summary.map(|text| (Place::Summary, text)))
                .chain([(Place::Text, body)])
                .chain(pictures.chain(files).map(|text| (Place::Text, text)))
                .chain(fields.map(|text| (Place::Text, text))),
        )
    }
}

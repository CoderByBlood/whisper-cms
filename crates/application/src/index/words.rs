//! The words by which an item is found (specs/030-site-search FR-002).

use std::collections::BTreeSet;

use domain::content::{
    ContentItem, ContentTitle, ContentType, ContentTypes, Excerpt, FieldValue, TermId, TermPath,
    TermSet,
};
use domain::media::MediaText;
use domain::search::{ItemWords, Place, Vocabulary};

/// What the words of an item are read from, besides the item.
pub(super) struct Texts<'a> {
    pub(super) types: &'a ContentTypes,
    pub(super) terms: &'a TermSet,
}

impl Texts<'_> {
    /// The words of `item`, whose body has the text `body`: of its title, of its excerpt and the
    /// names of its terms and of those above them, and of its body, the texts of its media, and searchable fields.
    pub(super) fn words(
        &self,
        vocabulary: &mut Vocabulary,
        item: &ContentItem,
        body: &str,
    ) -> ItemWords {
        let details = item.details();
        let held: BTreeSet<TermId> = self
            .terms
            .item_terms(&item.id())
            .iter()
            .flat_map(|id| {
                let above = id.path().with_ancestors().map(TermPath::of_ancestor);
                above.map(|path| TermId::new(id.taxonomy().clone(), path))
            })
            .collect();
        let names = held.iter().filter_map(|id| self.terms.term(id));
        let names = names.map(|term| term.name().as_str());
        let excerpt = details.excerpt.as_ref().map(Excerpt::as_str);
        let summary = excerpt.into_iter().chain(names);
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

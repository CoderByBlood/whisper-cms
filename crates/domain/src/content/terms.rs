//! The rules about the terms of the whole site: definitions, references, and the default category
//! (specs/012-taxonomies research R2, R3, R4).

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Assignments, ContentId, ContentItem, ContentKind, ContentSet, Taxonomies, Taxonomy,
    TaxonomySlug, Term, TermId, TermPath, TypeSlug,
};

/// How many items of each kind hold a term or a term below it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TermCounts {
    /// The posts.
    pub posts: u64,
    /// The pages.
    pub pages: u64,
    /// The items of each declared type that has any, by slug.
    pub custom: BTreeMap<TypeSlug, u64>,
}

/// Where a term conflict is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TermPlace {
    /// A definition in a taxonomy's term file.
    Definition {
        /// The taxonomy of the file.
        taxonomy: TaxonomySlug,
        /// The path it defines.
        path: TermPath,
        /// Its place among the file's definitions.
        index: usize,
    },
    /// A reference in an item's front matter.
    Reference {
        /// The item.
        item: ContentId,
        /// The taxonomy of the field.
        taxonomy: TaxonomySlug,
        /// The reference as written.
        reference: TermPath,
    },
    /// The site's default category.
    DefaultCategory {
        /// The path the site names.
        path: TermPath,
    },
}

/// Why a definition, a reference, or the default category does not fit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TermReason {
    /// An earlier definition of the file has the same path.
    DuplicateTerm {
        /// The earlier definition's place in the file.
        other: usize,
    },
    /// The definition's parent path is not defined in the same file.
    MissingParent {
        /// The parent.
        parent: TermPath,
    },
    /// A path deeper than one slug in a flat taxonomy.
    NestedFlatTerm,
    /// A reference to a hierarchical taxonomy, or the default category, names no defined term.
    UndefinedTerm,
    /// A slug that is the last slug of several defined terms.
    AmbiguousTerm {
        /// The terms it could name, in path order.
        paths: Vec<TermPath>,
    },
    /// An earlier reference of the item names the same term.
    DuplicateAssignment {
        /// The term.
        term: TermPath,
    },
}

/// One conflict and its place.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TermConflict {
    /// Where it is.
    pub place: TermPlace,
    /// What is wrong.
    pub reason: TermReason,
}

/// The terms of a site and the terms of each item, once every reference is resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TermSet {
    terms: BTreeMap<TermId, Term>,
    items: BTreeMap<ContentId, Vec<TermId>>,
    /// The category each item's addresses take (specs/014-permalinks-url-resolution).
    categories: BTreeMap<ContentId, TermPath>,
}

impl TermSet {
    /// Checks `definitions`, each taxonomy's terms in file order, and the references of `items`
    /// against them and `taxonomies`. Definitions of taxonomies `taxonomies` does not declare,
    /// and references of taxonomies that do not classify their item's kind, are the file check's
    /// to report and are left out here.
    ///
    /// Returns the terms and item terms without a conflict, and every conflict, sorted by place
    /// (definitions by file and path, then references by item), the same whatever the order of
    /// the files and the items. A conflicted definition or reference is left out, so the set is
    /// still usable and every problem of a site is found in one check.
    #[must_use]
    pub fn check(
        taxonomies: &Taxonomies,
        definitions: Vec<(TaxonomySlug, Vec<Term>)>,
        items: &ContentSet,
    ) -> (Self, Vec<TermConflict>) {
        Self::resolved(taxonomies, definitions, &items.items().collect::<Vec<_>>())
    }

    /// The terms `definitions` define and those of `items`, as [`TermSet::check`] finds them,
    /// leaving out whatever conflicts. The items need not be the whole site nor fit together: an
    /// item's terms depend on the definitions alone (specs/015-redirects research R3).
    #[must_use]
    pub fn of(
        taxonomies: &Taxonomies,
        definitions: Vec<(TaxonomySlug, Vec<Term>)>,
        items: &[&ContentItem],
    ) -> Self {
        Self::resolved(taxonomies, definitions, items).0
    }

    /// The terms of `definitions` and `items`, and every conflict.
    fn resolved(
        taxonomies: &Taxonomies,
        definitions: Vec<(TaxonomySlug, Vec<Term>)>,
        items: &[&ContentItem],
    ) -> (Self, Vec<TermConflict>) {
        let mut conflicts = Vec::new();
        let mut terms = BTreeMap::new();
        for (taxonomy, file) in definitions {
            if let Some(declared) = taxonomies.get(&taxonomy) {
                define(declared, file, &mut terms, &mut conflicts);
            }
        }
        let default = default_category(taxonomies, &terms, &mut conflicts);
        let mut resolver = Resolver {
            taxonomies,
            last_slugs: last_slugs(&terms),
            defined: terms,
            used: BTreeMap::new(),
            conflicts,
        };
        let mut categories = BTreeMap::new();
        let item_terms: BTreeMap<ContentId, Vec<TermId>> = items
            .iter()
            .map(|item| {
                let id = item.id();
                let (held, category) = resolver.item(&id, &item.details().terms, default.as_ref());
                if let Some(category) = category {
                    categories.insert(id.clone(), category);
                }
                (id, held)
            })
            .filter(|(_, held)| !held.is_empty())
            .collect();
        let Resolver {
            defined: mut terms,
            used,
            mut conflicts,
            ..
        } = resolver;
        terms.extend(used);
        conflicts.sort();
        (
            Self {
                terms,
                items: item_terms,
                categories,
            },
            conflicts,
        )
    }

    /// The terms of `taxonomy` in path order: the defined ones, and the undefined flat terms an
    /// item uses.
    pub fn terms(&self, taxonomy: &TaxonomySlug) -> impl Iterator<Item = &Term> {
        self.terms
            .values()
            .filter(move |term| term.id().taxonomy() == taxonomy)
    }

    /// The term `id`.
    #[must_use]
    pub fn term(&self, id: &TermId) -> Option<&Term> {
        self.terms.get(id)
    }

    /// The terms of item `id`, sorted: those its references name, and the default category for a
    /// post without categories.
    #[must_use]
    pub fn item_terms(&self, id: &ContentId) -> &[TermId] {
        self.items.get(id).map_or(&[], Vec::as_slice)
    }

    /// The full path of the category item `id`'s addresses take: the first category it lists
    /// that is a term, or the default category for a post that lists none.
    #[must_use]
    pub fn category(&self, id: &ContentId) -> Option<&TermPath> {
        self.categories.get(id)
    }

    /// How many items of each kind hold each term or a term below it, each item counted once for a
    /// term: for every term, the numbers of each kind that [`TermSet::holding`] gives, found in
    /// one pass over the items. A term no item holds is left out.
    #[must_use]
    pub fn counts(&self) -> BTreeMap<TermId, TermCounts> {
        // Few terms have many items, so each item counts for the terms it lists, with their
        // ancestors, by reference, and only the terms found are copied.
        let mut counts: BTreeMap<(&TaxonomySlug, &str), TermCounts> = BTreeMap::new();
        for (id, held) in &self.items {
            let expanded: BTreeSet<(&TaxonomySlug, &str)> = held
                .iter()
                .flat_map(|term| {
                    term.path()
                        .with_ancestors()
                        .map(|path| (term.taxonomy(), path))
                })
                .collect();
            for term in expanded {
                let count = counts.entry(term).or_default();
                match id.kind() {
                    ContentKind::Post => count.posts += 1,
                    ContentKind::Page => count.pages += 1,
                    ContentKind::Custom(slug) => *count.custom.entry(slug).or_default() += 1,
                }
            }
        }
        counts
            .into_iter()
            .map(|((taxonomy, path), count)| {
                let path = TermPath::of_ancestor(path);
                (TermId::new(taxonomy.clone(), path), count)
            })
            .collect()
    }

    /// The items holding `term` or a term below it, each once, in identity order.
    pub fn holding(&self, term: &TermId) -> impl Iterator<Item = &ContentId> {
        let term = term.clone();
        self.items.iter().filter_map(move |(id, held)| {
            held.iter()
                .any(|id| id.taxonomy() == term.taxonomy() && id.path().is_within(term.path()))
                .then_some(id)
        })
    }
}

/// Adds the definitions of `file`, of `taxonomy`, that fit to `terms`, and the conflicts of the
/// others to `conflicts`.
fn define(
    taxonomy: &Taxonomy,
    file: Vec<Term>,
    terms: &mut BTreeMap<TermId, Term>,
    conflicts: &mut Vec<TermConflict>,
) {
    let paths: BTreeSet<TermPath> = file.iter().map(|term| term.id().path().clone()).collect();
    let mut first: BTreeMap<TermPath, usize> = BTreeMap::new();
    for (index, term) in file.into_iter().enumerate() {
        let path = term.id().path().clone();
        let reason = if let Some(other) = first.get(&path) {
            Some(TermReason::DuplicateTerm { other: *other })
        } else if !taxonomy.hierarchical() && path.depth() > 1 {
            Some(TermReason::NestedFlatTerm)
        } else {
            path.parent()
                .filter(|parent| !paths.contains(parent))
                .map(|parent| TermReason::MissingParent { parent })
        };
        first.entry(path.clone()).or_insert(index);
        match reason {
            Some(reason) => conflicts.push(TermConflict {
                place: TermPlace::Definition {
                    taxonomy: taxonomy.slug().clone(),
                    path,
                    index,
                },
                reason,
            }),
            None => {
                terms.insert(term.id().clone(), term);
            }
        }
    }
}

/// The site's default category, when it is set and defined; when it is set but not defined, a
/// conflict.
fn default_category(
    taxonomies: &Taxonomies,
    terms: &BTreeMap<TermId, Term>,
    conflicts: &mut Vec<TermConflict>,
) -> Option<TermId> {
    let path = taxonomies.default_category()?;
    let id = TermId::new(TaxonomySlug::categories(), path.clone());
    if terms.contains_key(&id) {
        Some(id)
    } else {
        conflicts.push(TermConflict {
            place: TermPlace::DefaultCategory { path: path.clone() },
            reason: TermReason::UndefinedTerm,
        });
        None
    }
}

/// Each hierarchical or flat term's path, by its taxonomy and last slug, for bare-slug references.
fn last_slugs(terms: &BTreeMap<TermId, Term>) -> BTreeMap<(TaxonomySlug, String), Vec<TermPath>> {
    let mut found: BTreeMap<(TaxonomySlug, String), Vec<TermPath>> = BTreeMap::new();
    for id in terms.keys() {
        found
            .entry((id.taxonomy().clone(), id.path().last().to_owned()))
            .or_default()
            .push(id.path().clone());
    }
    found
}

/// The state of resolving the items' references.
struct Resolver<'a> {
    taxonomies: &'a Taxonomies,
    defined: BTreeMap<TermId, Term>,
    last_slugs: BTreeMap<(TaxonomySlug, String), Vec<TermPath>>,
    /// The undefined flat terms items use.
    used: BTreeMap<TermId, Term>,
    conflicts: Vec<TermConflict>,
}

impl Resolver<'_> {
    /// The terms of item `id`, which lists `assigned`, sorted, with `default` for a post without
    /// categories; and the first category it holds, or that default.
    fn item(
        &mut self,
        id: &ContentId,
        assigned: &Assignments,
        default: Option<&TermId>,
    ) -> (Vec<TermId>, Option<TermPath>) {
        let mut held: BTreeSet<TermId> = BTreeSet::new();
        let mut first: Option<TermPath> = None;
        let classifying = assigned.iter().filter_map(|(slug, references)| {
            self.taxonomies
                .get(slug)
                .filter(|taxonomy| taxonomy.classifies(id.kind()))
                .map(|taxonomy| (taxonomy, references))
        });
        let classifying: Vec<(&Taxonomy, &[TermPath])> = classifying.collect();
        for (taxonomy, references) in classifying {
            for reference in references {
                let place = || TermPlace::Reference {
                    item: id.clone(),
                    taxonomy: taxonomy.slug().clone(),
                    reference: reference.clone(),
                };
                match self.resolve(taxonomy, reference) {
                    Ok(term) if held.contains(&term) => self.conflicts.push(TermConflict {
                        place: place(),
                        reason: TermReason::DuplicateAssignment {
                            term: term.path().clone(),
                        },
                    }),
                    Ok(term) => {
                        if first.is_none() && term.taxonomy() == &TaxonomySlug::categories() {
                            first = Some(term.path().clone());
                        }
                        held.insert(term);
                    }
                    Err(reason) => self.conflicts.push(TermConflict {
                        place: place(),
                        reason,
                    }),
                }
            }
        }
        let uncategorized = assigned.get(&TaxonomySlug::categories()).is_empty();
        if id.kind() == ContentKind::Post && uncategorized {
            first = default.map(|term| term.path().clone());
            held.extend(default.cloned());
        }
        (held.into_iter().collect(), first)
    }

    /// The term `reference` names in `taxonomy`: a defined term at its path, or the one whose
    /// last slug it is; in a flat taxonomy, an undefined term otherwise.
    fn resolve(&mut self, taxonomy: &Taxonomy, reference: &TermPath) -> Result<TermId, TermReason> {
        let id = TermId::new(taxonomy.slug().clone(), reference.clone());
        if self.defined.contains_key(&id) {
            return Ok(id);
        }
        if !taxonomy.hierarchical() {
            if reference.depth() > 1 {
                return Err(TermReason::NestedFlatTerm);
            }
            self.used
                .entry(id.clone())
                .or_insert_with(|| Term::undefined(id.clone()));
            return Ok(id);
        }
        let key = (taxonomy.slug().clone(), reference.as_str().to_owned());
        match self.last_slugs.get(&key).map(Vec::as_slice) {
            Some([only]) => Ok(TermId::new(taxonomy.slug().clone(), only.clone())),
            Some(paths) if reference.depth() == 1 && paths.len() > 1 => {
                Err(TermReason::AmbiguousTerm {
                    paths: paths.to_vec(),
                })
            }
            _ => Err(TermReason::UndefinedTerm),
        }
    }
}

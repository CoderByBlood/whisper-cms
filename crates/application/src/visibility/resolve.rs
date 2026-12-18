//! What a request address names for visitors (specs/014-permalinks-url-resolution research R5).

use domain::address::{Address, Addresses, PageNumber, Paged, RequestPath, Resolution, Target};
use domain::content::{ContentKind, TermId};

use domain::configuration::BaseAddress;
use domain::repository::CommitId;
use jiff::Timestamp;
use tracing::Span;

use super::Visitors;
use super::list::{ListError, same_site};
use crate::content::SiteRules;
use crate::index::{ContentIndex, IndexError, IndexStore};

/// What `resolve_address` answers of one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressReport {
    /// The commit the answer is for: the index's, which is the one checked out.
    pub commit: CommitId,
    /// The moment the answer is for.
    pub moment: Timestamp,
    /// The request, as given.
    pub request: String,
    /// What it names; [`Resolution::NotFound`] for a malformed request.
    pub resolution: Resolution,
}

/// What `request`, a path or a full address under `base`, names for visitors at `moment` in the
/// index of `store`, after checking that the index was built from `checked_out` with the time
/// zone, the content types, the taxonomies, and the permalinks of `rules`. A malformed request is
/// [`Resolution::NotFound`] without the index being read (FR-010). Runs in the span
/// `whisper.address.resolve`, with the outcome and the kind of target, never the address
/// (research R10).
///
/// # Errors
///
/// As [`super::list_content`].
pub fn resolve_address<S: IndexStore>(
    store: &S,
    checked_out: &CommitId,
    rules: SiteRules<'_>,
    base: &BaseAddress,
    request: &str,
    moment: Timestamp,
) -> Result<AddressReport, ListError> {
    let span = resolve_span();
    let report = |resolution| AddressReport {
        commit: checked_out.clone(),
        moment,
        request: request.to_owned(),
        resolution,
    };
    span.in_scope(|| match RequestPath::parse(request, base) {
        Err(_) => {
            span.record("outcome", "malformed");
            Ok(report(Resolution::NotFound))
        }
        Ok(path) => {
            let index = store.open()?;
            same_site(index.build(), checked_out, rules)?;
            // A failing read comes only from a damaged index.
            Visitors::new(&index, moment)
                .resolve(&path)
                .map(|resolution| {
                    record(&span, &resolution);
                    report(resolution)
                })
                .map_err(ListError::from)
        }
    })
}

/// The span of a resolution; not generic, so it is made once whatever the store.
fn resolve_span() -> Span {
    tracing::info_span!(
        "whisper.address.resolve",
        outcome = tracing::field::Empty,
        target = tracing::field::Empty,
    )
}

/// Records the outcome of `resolution` and the kind of its target in `span`.
fn record(span: &Span, resolution: &Resolution) {
    let (outcome, target) = match resolution {
        Resolution::Found { target, .. } => ("found", Some(&target.target)),
        Resolution::Redirect { target, .. } => ("redirect", Some(&target.target)),
        Resolution::NotFound => ("not_found", None),
    };
    span.record("outcome", outcome);
    if let Some(target) = target {
        span.record(
            "target",
            match target {
                Target::Item(_) => "item",
                Target::Term(_) => "term",
                Target::Listing(_) => "listing",
                Target::Date { .. } => "date",
                Target::Author { .. } => "author",
            },
        );
    }
}

impl<I: ContentIndex> Visitors<'_, I> {
    /// What `request`, already parsed with the site's base address, names for visitors at the
    /// moment: a trailing numbered page is split off, then the rest is looked up as an address
    /// the index stores, or else read as the shape of a date or author archive (research R5
    /// steps 2–6). An item is found while visitors see it, and has only its first page; a term's
    /// archive while the term is defined or holds a visible item; a listing, a date or author
    /// archive, and each numbered page while it holds a visible item. A request written
    /// otherwise than the canonical address of what it names is a [`Resolution::Redirect`] there.
    /// Anything else, a hidden item included, is [`Resolution::NotFound`] (FR-008). The same
    /// index, moment, and request always give the same resolution (FR-007).
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn resolve(&self, request: &RequestPath) -> Result<Resolution, IndexError> {
        let build = self.index.build();
        let addresses = build.addresses();
        let (rest, page) = request.clone().split_page(&build.permalinks.page_base);
        let page = page.unwrap_or(PageNumber::FIRST);
        self.index
            .by_address(&rest.key())
            .map(|stored| stored.or_else(|| addresses.shape(rest.segments())))
            .and_then(|target| {
                target
                    .map(|target| {
                        self.shown(addresses, &target, page)
                            .map(|address| address.map(|address| (target, address)))
                    })
                    .transpose()
            })
            .map(|shown| {
                shown
                    .flatten()
                    .map_or(Resolution::NotFound, |(target, address)| {
                        let target = Paged { target, page };
                        if request.is_written_as(&address) {
                            Resolution::Found { target, address }
                        } else {
                            Resolution::Redirect { target, address }
                        }
                    })
            })
    }

    /// The canonical address of `target`'s page `page`, if visitors see it. The index is read
    /// through combinators rather than `?`, as its failures come only from a damaged index.
    fn shown(
        &self,
        addresses: Addresses<'_>,
        target: &Target,
        page: PageNumber,
    ) -> Result<Option<Address>, IndexError> {
        let build = self.index.build();
        let offset = page.offset(build.permalinks.per_page.get());
        let first = page == PageNumber::FIRST;
        let any = |found: Vec<_>| !found.is_empty();
        let holds = match target {
            Target::Item(id) => return self.address(id).map(|address| address.filter(|_| first)),
            Target::Term(id) => self.term_holds(id, offset, first),
            Target::Listing(kind) => self.items(*kind, offset, 1).map(any),
            Target::Date { kind, date } => {
                let (from, until) = date.range(&build.zone);
                self.index
                    .between(self.moment, *kind, from, until, offset, 1)
                    .map(any)
            }
            Target::Author { kind, name } => self
                .index
                .by_author(self.moment, *kind, name, offset, 1)
                .map(any),
        };
        holds.map(|holds| {
            holds
                .then(|| addresses.target(target))
                .flatten()
                .map(|address| addresses.paged(address, page))
        })
    }

    /// Whether the archive of `id` has a page whose first item is at `offset`: its first page
    /// while the term is defined, and any page while one of the kinds its taxonomy classifies has
    /// a visible item there, each kind's items paged on their own.
    fn term_holds(&self, id: &TermId, offset: u64, first: bool) -> Result<bool, IndexError> {
        let kinds: Vec<ContentKind> = self
            .index
            .build()
            .taxonomies
            .get(id.taxonomy())
            .map_or_else(Vec::new, |taxonomy| {
                taxonomy.kinds().iter().copied().collect()
            });
        self.index.term(id).and_then(|term| {
            let defined = term.is_some_and(|term| term.term.is_defined());
            if first && defined {
                return Ok(true);
            }
            kinds
                .into_iter()
                .map(|kind| {
                    self.index
                        .term_items(self.moment, id, kind, offset, 1)
                        .map(|items| !items.is_empty())
                })
                .find(|held| held.as_ref().map_or(true, |held| *held))
                .unwrap_or(Ok(false))
        })
    }
}

//! What a request address names for visitors (specs/014-permalinks-url-resolution research R5,
//! specs/015-redirects research R5).

use domain::address::{Address, FrontPage, PageNumber, Paged, RequestPath, Resolution, Target};
use domain::content::{ContentKind, TermId};
use domain::discovery::DiscoveryFile;
use domain::feed::{Feed, FeedFormat, FeedOf};
use domain::redirect::{
    Destination, MAX_CHAIN, MAX_SOURCE_SEGMENTS, RedirectReason, StoredRedirect,
};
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

/// What `request`, a path or a full address under the base address of `rules`, names for visitors at `moment` in the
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
    span.in_scope(|| match RequestPath::parse(request, rules.base) {
        Err(_) => {
            span.record("outcome", "malformed");
            Ok(report(Resolution::NotFound))
        }
        Ok(path) => {
            let index = store.open()?;
            same_site(index.build(), checked_out, rules)?;
            // A failing read comes only from a damaged index.
            Visitors::new(&index, moment)
                .with_files(rules.files)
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
        Resolution::Redirect { target, reason, .. } => (
            match reason {
                RedirectReason::Canonical => "redirect",
                RedirectReason::Declared => "declared",
                RedirectReason::Automatic => "automatic",
            },
            target.as_ref().map(|t| &t.target),
        ),
        Resolution::File(_) => ("file", None),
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
                Target::Search => "search",
                Target::Feed(_) => "feed",
            },
        );
    }
}

/// Something visitors see, its canonical address, and why a request for another address leads
/// there.
struct Seen {
    target: Paged,
    address: Address,
    reason: RedirectReason,
}

impl Seen {
    /// The answer to `request`, which names it.
    fn answer(self, request: &RequestPath) -> Resolution {
        let Self {
            target,
            address,
            reason,
        } = self;
        match reason {
            RedirectReason::Canonical if request.is_written_as(&address) => {
                Resolution::Found { target, address }
            }
            reason => Resolution::Redirect {
                to: Destination::site(address),
                target: Some(target),
                permanent: true,
                reason,
            },
        }
    }
}

/// The answer that a declared redirect leads to `to`, where `target` is.
const fn leads(to: Destination, target: Option<Paged>, permanent: bool) -> Resolution {
    Resolution::Redirect {
        to,
        target,
        permanent,
        reason: RedirectReason::Declared,
    }
}

impl<I: ContentIndex> Visitors<'_, I> {
    /// What `request`, already parsed with the site's base address, names for visitors at the
    /// moment, the first of (specs/015-redirects research R5):
    ///
    /// 1. what visitors see at the address, [`Resolution::canonical`] when it is written
    ///    otherwise than canonically;
    /// 2. the redirect declared from exactly the address, or the nearest one above it of
    ///    everything below;
    /// 3. what had the address, or the one a numbered page is of, in an earlier commit: the last
    ///    to leave it of those visitors see;
    /// 4. a numbered page of an archive or listing written with a page base of an earlier commit;
    /// 5. the feed of a page that a redirect or an earlier address leads to
    ///    (specs/031-feeds research R1).
    ///
    /// Before all of them come the files for crawlers that the site has, and after them the addresses that
    /// `WordPress` has its sitemap at (specs/038-sitemaps-discovery research R15). Neither reads the index.
    ///
    /// Anything else, a hidden item and an address that only led to one included, is
    /// [`Resolution::NotFound`]. A declared redirect to an address of the site is followed, so the
    /// answer is the last address, or where the last redirect leads when nothing is there; after
    /// [`MAX_CHAIN`] declared redirects the answer is [`Resolution::NotFound`]. The same index,
    /// moment, and request always give the same resolution.
    ///
    /// # Errors
    ///
    /// [`IndexError::Damaged`].
    pub fn resolve(&self, request: &RequestPath) -> Result<Resolution, IndexError> {
        let resolution = self.follow(request.clone(), None)?;
        let former = DiscoveryFile::FormerSitemap;
        Ok(match resolution {
            Resolution::NotFound if self.file(request).as_ref() == Some(&former) => {
                Resolution::File(former)
            }
            resolution => resolution,
        })
    }

    /// The file for crawlers that `request` names, if the site has it.
    fn file(&self, request: &RequestPath) -> Option<DiscoveryFile> {
        DiscoveryFile::of(request).filter(|file| self.files.has(file))
    }

    /// The answer of [`Self::resolve`] for `request`, which a declared redirect led to when
    /// `declared` says where it leads and whether for good.
    pub(super) fn follow(
        &self,
        request: RequestPath,
        declared: Option<(Destination, bool)>,
    ) -> Result<Resolution, IndexError> {
        self.walk(request, declared, true)
    }

    /// As [`Self::follow`], but finds no feeds unless `feeds`: what a feed belongs to is a page.
    fn walk(
        &self,
        mut request: RequestPath,
        mut declared: Option<(Destination, bool)>,
        feeds: bool,
    ) -> Result<Resolution, IndexError> {
        for _ in 0..=MAX_CHAIN {
            let permanent = declared.as_ref().is_none_or(|(_, permanent)| *permanent);
            let file = self.file(&request);
            if let Some(file) = file.filter(|file| *file != DiscoveryFile::FormerSitemap) {
                return Ok(match declared {
                    Some((to, _)) => leads(to, None, permanent),
                    None => Resolution::File(file),
                });
            }
            let mut seen = self.present(&request)?;
            if seen.is_none() && feeds {
                seen = self.feed(&request)?;
            }
            let next = if seen.is_none() {
                self.declared(&request)?
            } else {
                None
            };
            if let Some((to, for_good)) = next {
                let permanent = permanent && for_good;
                match &to {
                    Destination::Site { address, slash } => {
                        request = RequestPath::of(address, *slash);
                        declared = Some((to, permanent));
                    }
                    Destination::Elsewhere(_) => return Ok(leads(to, None, permanent)),
                }
            } else {
                let found = match seen {
                    Some(seen) => Some(seen),
                    None => self.former(&request)?,
                };
                return match (found, declared) {
                    (Some(found), None) => Ok(found.answer(&request)),
                    (Some(found), Some(_)) => Ok(leads(
                        Destination::site(found.address),
                        Some(found.target),
                        permanent,
                    )),
                    (None, declared) if feeds => self.moved(&request, declared),
                    (None, _) => Ok(Resolution::NotFound),
                };
            }
        }
        Ok(Resolution::NotFound)
    }

    /// What visitors see at `request`: a trailing numbered page is split off, then the rest is
    /// looked up as an address the index stores, or else read as the shape of a date or author
    /// archive. An item is found while visitors see it, and has only its first page; a term's
    /// archive while the term is defined or holds a visible item; the listing of the posts always;
    /// another listing, a date or author archive, and each numbered page while it holds a visible item.
    fn present(&self, request: &RequestPath) -> Result<Option<Seen>, IndexError> {
        let (rest, page) = request
            .clone()
            .split_page(&self.index.build().permalinks.page_base);
        let page = page.unwrap_or(PageNumber::FIRST);
        self.named(&rest, page)
            .and_then(|target| self.seen(target, page, RedirectReason::Canonical))
    }

    /// The feed that visitors see at `request`: that of the page that they see at the address before
    /// its ending. A numbered page has none.
    fn feed(&self, request: &RequestPath) -> Result<Option<Seen>, IndexError> {
        let Some((rest, format)) = self.split_feed(request) else {
            return Ok(None);
        };
        // The feed of the posts stays at the top, whatever is at the home address.
        let of = if rest.segments().is_empty() {
            Some(Paged {
                target: FeedOf::Posts.page(),
                page: PageNumber::FIRST,
            })
        } else {
            self.present(&rest)?.map(|page| page.target)
        };
        self.feed_of(of.as_ref(), format, RedirectReason::Canonical)
    }

    /// The request for the page that the feed at `request` belongs to, and the format, if it is written
    /// like one.
    fn split_feed(&self, request: &RequestPath) -> Option<(RequestPath, FeedFormat)> {
        let base = self.index.build().permalinks.feeds.as_ref()?;
        let (rest, format, _) = request.split_feed(base)?;
        Some((rest, format))
    }

    /// The feed in `format` of the page `of`, if visitors see one.
    fn feed_of(
        &self,
        of: Option<&Paged>,
        format: FeedFormat,
        reason: RedirectReason,
    ) -> Result<Option<Seen>, IndexError> {
        let of = of
            .filter(|paged| paged.page == PageNumber::FIRST)
            .and_then(|paged| FeedOf::of(&paged.target));
        let feed = of.map(|of| Target::Feed(Feed { of, format }));
        self.seen(feed, PageNumber::FIRST, reason)
    }

    /// The answer when there is nothing at `request`, to which redirects led when `declared` says
    /// so: the feed of the page that the address before its ending leads to, if it is written like a
    /// feed. Nobody knows whether another site has one.
    fn moved(
        &self,
        request: &RequestPath,
        declared: Option<(Destination, bool)>,
    ) -> Result<Resolution, IndexError> {
        let mut found = None;
        if let Some((rest, format)) = self.split_feed(request)
            && let Resolution::Redirect {
                target,
                permanent,
                reason,
                ..
            } = self.walk(rest, None, false)?
        {
            let feed = self.feed_of(target.as_ref(), format, reason)?;
            found = feed.map(|feed| (feed, permanent));
        }
        let so_far = declared.as_ref().is_none_or(|(_, permanent)| *permanent);
        Ok(match (found, declared) {
            (Some((feed, permanent)), declared) => Resolution::Redirect {
                to: Destination::site(feed.address),
                target: Some(feed.target),
                permanent: permanent && so_far,
                reason: declared.map_or(feed.reason, |_| RedirectReason::Declared),
            },
            (None, Some((to, _))) => leads(to, None, so_far),
            (None, None) => Resolution::NotFound,
        })
    }

    /// What has the address of `request`, seen or not, for page `page` of it. The index has the listing of
    /// the posts at the home address: its first page is the front page while one is in force, and the
    /// others are the listing's still, wherever it is.
    fn named(&self, request: &RequestPath, page: PageNumber) -> Result<Option<Target>, IndexError> {
        let addresses = self.index.build().addresses();
        self.index.by_address(&request.key()).and_then(|stored| {
            let named = stored.or_else(|| addresses.shape(request.segments()));
            match named {
                Some(Target::Listing(ContentKind::Post)) if page == PageNumber::FIRST => self
                    .front()
                    .map(|front| front.map_or(named, |front| Some(Target::Item(front.page)))),
                named => Ok(named),
            }
        })
    }

    /// What is at the address of `target`: the listing of the posts for the posts page, while it is in
    /// force.
    fn stands_for(&self, target: Target) -> Result<Target, IndexError> {
        let front = self.index.build().permalinks.front.as_ref();
        let is_posts =
            |front: &FrontPage| matches!(&target, Target::Item(id) if front.is_posts(id));
        if !front.is_some_and(is_posts) {
            return Ok(target);
        }
        self.front().map(|front| {
            let posts = front.and_then(|front| front.posts);
            posts.map_or(target, |_| Target::Listing(ContentKind::Post))
        })
    }

    /// Page `page` of `target`, if visitors see it.
    fn seen(
        &self,
        target: Option<Target>,
        page: PageNumber,
        reason: RedirectReason,
    ) -> Result<Option<Seen>, IndexError> {
        let Some(target) = target else {
            return Ok(None);
        };
        self.stands_for(target).and_then(|target| {
            self.shown(&target, page).map(|address| {
                address.map(|address| Seen {
                    target: Paged { target, page },
                    address,
                    reason,
                })
            })
        })
    }

    /// Where the declared redirect that applies to `request` leads, and whether for good: one
    /// lookup for the address and each one above it.
    fn declared(&self, request: &RequestPath) -> Result<Option<(Destination, bool)>, IndexError> {
        let key = request.key();
        for above in key.up(MAX_SOURCE_SEGMENTS) {
            let stored = self.index.redirect(&above)?;
            let applies = stored
                .as_ref()
                .and_then(StoredRedirect::declared)
                .filter(|redirect| redirect.covers(&key));
            if let Some(redirect) = applies {
                let to = redirect.destination(&request.address(), request.ends_in_slash());
                return Ok(Some((to, redirect.permanent())));
            }
        }
        Ok(None)
    }

    /// The address of `target`, if visitors see it.
    pub(crate) fn address_of(&self, target: &Target) -> Result<Option<Address>, IndexError> {
        self.shown(target, PageNumber::FIRST)
    }

    /// What `request` named in an earlier commit: as a whole; or as a numbered page, with the
    /// present page base or an earlier one, of what its address before that names or named.
    fn former(&self, request: &RequestPath) -> Result<Option<Seen>, IndexError> {
        let permalinks = &self.index.build().permalinks;
        if let Some(seen) = self.holder(request, PageNumber::FIRST)? {
            return Ok(Some(seen));
        }
        if let (rest, Some(page)) = request.clone().split_page(&permalinks.page_base) {
            return self.holder(&rest, page);
        }
        for page_base in &self.index.build().former_page_bases {
            if let (rest, Some(page)) = request.clone().split_page(page_base) {
                // Only an archive or a listing has numbered pages.
                let paged = self
                    .named(&rest, page)?
                    .filter(|target| !matches!(target, Target::Item(_)));
                return match self.seen(paged, page, RedirectReason::Automatic)? {
                    Some(seen) => Ok(Some(seen)),
                    None => self.holder(&rest, page),
                };
            }
        }
        Ok(None)
    }

    /// Page `page` of the first of those that had the address of `request` of which visitors see
    /// it.
    fn holder(&self, request: &RequestPath, page: PageNumber) -> Result<Option<Seen>, IndexError> {
        let stored = self.index.redirect(&request.key())?;
        for holder in stored.iter().flat_map(StoredRedirect::holders) {
            let target = Some(holder.target.clone());
            if let Some(seen) = self.seen(target, page, RedirectReason::Automatic)? {
                return Ok(Some(seen));
            }
        }
        Ok(None)
    }

    /// The canonical address of `target`'s page `page`, if visitors see it. The index is read
    /// through combinators rather than `?`, as its failures come only from a damaged index.
    fn shown(&self, target: &Target, page: PageNumber) -> Result<Option<Address>, IndexError> {
        let build = self.index.build();
        let addresses = build.addresses();
        let offset = page.offset(build.permalinks.per_page.get());
        let first = page == PageNumber::FIRST;
        let any = |found: Vec<_>| !found.is_empty();
        let holds = match target {
            Target::Item(id) => return self.address(id).map(|address| address.filter(|_| first)),
            Target::Term(id) => self.term_holds(id, offset, first),
            // It is there also before the first post.
            Target::Listing(ContentKind::Post) if first => Ok(true),
            Target::Listing(kind) | Target::Date { kind, .. } | Target::Author { kind, .. } => {
                self.held(target, *kind, offset, 1).map(any)
            }
            // Which pages it has depends on what is searched for, which is not in the address.
            Target::Search => Ok(true),
            Target::Feed(feed) if feed.of == FeedOf::Posts => return Ok(addresses.feed(feed)),
            // Any other feed exists while its page does.
            Target::Feed(feed) => {
                return self
                    .shown(&feed.of.page(), PageNumber::FIRST)
                    .map(|page| page.and_then(|_| addresses.feed(feed)));
            }
        };
        holds.and_then(|holds| {
            if !holds {
                return Ok(None);
            }
            let address = self.address_now(target);
            address.map(|address| address.map(|address| addresses.paged(address, page)))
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

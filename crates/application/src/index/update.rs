//! Bringing an index from one commit to another by the records that differ
//! (specs/039-live-content-updates research R1).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use domain::composed::composed;
use domain::configuration::Fingerprint;
use domain::content::{ContentId, ContentItem, PatternName};
use domain::media::MEDIA_DIRECTORY;
use domain::policy::PolicySet;
use domain::repository::RepositoryPath;

use super::commit_content::CommitContent;
use super::digest::{Digested, shown};
use super::history::Before;
use super::ports::{ContentIndex, IndexBuild, IndexError, IndexRebuild, IndexStore};
use super::prepared::{Making, Placed, Prepared, Sum};
use super::rebuild::{RebuildError, authors, body, build_record, index_commit, put_beside_items};
use super::redirects::kept_redirects;
use super::states::{Asked, ItemState, RecordName, RecordState};
use crate::configuration::ConfigurationFiles;
use crate::content::{
    CONTENT_DIRECTORY, ContentFiles, Formats, FrontMatter, SiteFile, SiteRules, check_changed,
    site_file,
};
use crate::markup::ContentMarkup;
use crate::media::PictureReader;
use crate::repository::SiteRepository;
use crate::telemetry::Metrics;
use crate::visibility::same_site;

/// What an update did.
#[derive(Clone, Debug, PartialEq)]
pub struct Updated {
    /// The build record committed.
    pub build: IndexBuild,
    /// Every item that visitors could find different from the index that the caller served, those that are gone
    /// included.
    pub changed: BTreeSet<ContentId>,
    /// How many records were written or removed.
    pub written: u64,
    /// Whether the whole index was built again.
    pub rebuilt: bool,
}

/// What the served index says of its site, for an update to another commit.
struct Served {
    states: BTreeMap<RecordName, RecordState>,
    /// The items whose files need not be read.
    known: BTreeMap<ContentId, ContentItem>,
    /// The items that asked for a file in `media/` that differs.
    showing: BTreeSet<ContentId>,
}

/// What a text asks for if it asks for the file at `path`, on a site with `rules`; `None` for a file that is always
/// read, or that is no content.
fn asked_at(path: &RepositoryPath, rules: SiteRules<'_>) -> Option<Asked> {
    let file = Path::new(path.as_str());
    if let Ok(below) = file.strip_prefix(CONTENT_DIRECTORY) {
        return match site_file(below, rules) {
            Some(SiteFile::Item(id)) => Some(Asked::Item(id)),
            Some(SiteFile::Terms(_)) | None => None,
        };
    }
    // Texts name it composed, however the file does.
    let path = RepositoryPath::new(composed(path.as_str()));
    path.ok().map(Asked::Medium)
}

impl Served {
    /// What `index` says, for an update to the commit of `content`; `None` if that cannot be found out from it, or if
    /// a setting differs that shapes what it holds, so that all is built again.
    fn read(
        index: &impl ContentIndex,
        content: &CommitContent<'_, impl SiteRepository>,
        rules: SiteRules<'_>,
        policy: Option<&PolicySet>,
    ) -> Option<Self> {
        let build = index.build();
        let same = same_site(build, &build.commit, rules).ok();
        same.filter(|()| build.authors == authors(policy))?;
        let under = [CONTENT_DIRECTORY, MEDIA_DIRECTORY].map(RepositoryPath::new);
        let under: Vec<RepositoryPath> = under.into_iter().filter_map(Result::ok).collect();
        let former = Some(&build.commit);
        let changes = {
            content
                .repository
                .changed_files(&content.commit, former, &under)
        }
        .ok()?;
        let mut showing = BTreeSet::new();
        // Those whose files differ, and those that ask for something that is gone, which may be wrong now.
        let mut read = BTreeSet::new();
        for change in changes {
            let Some(asked) = asked_at(&change.path, rules) else {
                continue;
            };
            let is_gone = change.is.is_none();
            let asking = if is_gone || matches!(asked, Asked::Medium(_)) {
                index.asked_for(&asked).ok()?
            } else {
                BTreeSet::new()
            };
            read.extend(asking.iter().filter(|_| is_gone).cloned());
            match asked {
                Asked::Item(id) => {
                    read.insert(id);
                }
                Asked::Medium(_) | Asked::Pattern(_) => showing.extend(asking),
            }
        }
        let states = index.states().ok()?;
        let known: Option<_> = items_of(&states)
            .filter(|id| !read.contains(*id))
            .map(|id| {
                let item = index.described(id).ok().flatten();
                item.map(|item| (id.clone(), item.item))
            })
            .collect();
        known.map(|known| Self {
            states,
            known,
            showing,
        })
    }

    /// The state of the item `id`.
    fn item(&self, id: &ContentId) -> Option<&ItemState> {
        let state = self.states.get(&RecordName::Item(id.clone()));
        state.and_then(|state| state.item.as_ref())
    }

    /// The items to make again of `site`, whose patterns are `patterns`: those whose files, facts, or addresses
    /// differ, and those that asked `index` for something that differs.
    fn remade(
        &self,
        index: &impl ContentIndex,
        site: &Prepared<'_>,
        patterns: &BTreeMap<PatternName, String>,
    ) -> Result<BTreeSet<ContentId>, IndexError> {
        let linked = site.linked();
        let shown_now = |id: &ContentId| linked.get(id).map(|(from, at)| shown(*from, *at));
        let there = |id: &ContentId| self.item(id).map(|state| state.shown);
        let ids = items_of(&self.states).chain(linked.keys());
        let moved = ids.filter(|id| shown_now(id) != there(id)).cloned();
        let now = { patterns.iter() }.map(|(name, body)| (name, Fingerprint::of(body.as_bytes())));
        let now: BTreeMap<&PatternName, Fingerprint> = now.collect();
        let before = self.states.iter().filter_map(|(name, state)| match name {
            RecordName::Pattern(name) => Some((name, state.stored)),
            _ => None,
        });
        let before: BTreeMap<&PatternName, Fingerprint> = before.collect();
        let names = before.keys().chain(now.keys());
        let rewritten = names.filter(|name| before.get(*name) != now.get(*name));
        let rewritten = rewritten.map(|name| Asked::Pattern((*name).clone()));
        let asked: BTreeSet<Asked> = moved.map(Asked::Item).chain(rewritten).collect();
        let mut remade = self.showing.clone();
        for asked in &asked {
            remade.extend(index.asked_for(asked)?);
        }
        remade.retain(|id| linked.contains_key(id));
        remade.extend(asked.into_iter().filter_map(|asked| match asked {
            Asked::Item(id) if linked.contains_key(&id) => Some(id),
            _ => None,
        }));
        let differs = |placed: &Placed<'_>| {
            let id = placed.0.id();
            let facts = self.item(&id).map(|state| state.facts);
            !self.known.contains_key(&id) || facts != Some(site.facts(*placed))
        };
        remade.extend(site.items().filter(differs).map(|placed| placed.0.id()));
        Ok(remade)
    }
}

/// The items that have one of `states`.
fn items_of(states: &BTreeMap<RecordName, RecordState>) -> impl Iterator<Item = &ContentId> {
    states.keys().filter_map(|name| match name {
        RecordName::Item(id) => Some(id),
        _ => None,
    })
}

/// Makes the index of `store` that of the commit of `content`, from the `served` index, which the caller has open: the
/// same as [`index_commit`] builds, by writing only the records that differ (specs/039-live-content-updates research
/// R1). It builds all of it again when more than half of the items would be made again, when a setting differs that
/// shapes an index (specs/040-blue-green-swaps research R4), and when the index of `store` is not the served one, or
/// the served one cannot tell what differs.
///
/// # Errors
///
/// As [`index_commit`]; whatever it is, the index of `store` is unchanged. The content is refused with the problems
/// that a check of all of it finds.
pub fn update(
    content: &CommitContent<'_, impl SiteRepository>,
    configurations: &impl ConfigurationFiles,
    formats: Formats<'_, impl FrontMatter, impl ContentMarkup + PictureReader>,
    (store, served): (&impl IndexStore, &impl ContentIndex),
    metrics: &impl Metrics,
    rules: SiteRules<'_>,
    policy: Option<&PolicySet>,
) -> Result<Updated, RebuildError> {
    let again = || {
        let rebuilt = {
            index_commit(
                content,
                configurations,
                formats,
                store,
                metrics,
                rules,
                policy,
            )
        }
        .and_then(|rebuilt| {
            let states = store.open().and_then(|index| index.states());
            states
                .map(|states| (rebuilt, states))
                .map_err(RebuildError::from)
        });
        // An index that cannot be read has no items that a visitor could have found.
        let before = served.states().unwrap_or_default();
        rebuilt.map(|(rebuilt, states)| Updated {
            build: rebuilt.build,
            changed: items_of(&before)
                .chain(items_of(&states))
                .cloned()
                .collect(),
            written: super::rebuild::number(states.len()),
            rebuilt: true,
        })
    };
    let Some(before) = Served::read(served, content, rules, policy) else {
        return again();
    };
    let known = &before.known;
    let checked = check_changed(
        content,
        formats,
        metrics,
        Path::new(""),
        rules,
        policy,
        known,
    );
    if let Some(invalid) = checked.invalid {
        return Err(RebuildError::Invalid(invalid));
    }
    let site = Prepared::new(rules, &checked);
    let remade = before.remade(served, &site, &checked.patterns)?;
    if remade.len() * 2 > checked.set.items().count() {
        return again();
    }
    let build = served.build();
    let walked = Before {
        commit: &build.commit,
        line: build.line,
        former: served.former()?,
        page_bases: &build.former_page_bases,
        items: known,
    };
    let kept = kept_redirects(
        content.repository,
        configurations,
        formats.front_matter,
        &content.commit,
        rules,
        &site.present,
        Some(walked),
    )?;
    let writing = match store.update(rules.types) {
        Ok(writing) => writing,
        Err(error @ (IndexError::InUse | IndexError::Unwritable { .. })) => {
            return Err(error.into());
        }
        Err(_) => return again(),
    };
    // Nobody else writes it from here on.
    if !store.open().is_ok_and(|index| index.build() == build) {
        drop(writing);
        return again();
    }
    let mut writing = Digested::new(writing, before.states.clone());
    let making = Making::new(&site, (content, Path::new("")), formats.markup);
    let of = (served, &before, &remade, &checked.files);
    let sum = write_items(&mut writing, making, content, of)?;
    put_beside_items(&mut writing, &site, &checked.patterns, &kept)
        .and_then(|_| writing.remove_rest())?;
    let build = build_record(content.commit.clone(), (rules, policy), &checked.set, &kept);
    let (build, written) = writing.commit(sum.of_site(&site, formats.markup, build))?;
    let gone = items_of(&before.states).filter(|id| checked.set.get(id).is_none());
    Ok(Updated {
        build,
        changed: gone.cloned().chain(remade).collect(),
        written,
        rebuilt: false,
    })
}

/// Makes the `remade` ones of the items that `making` is for and puts them into `writing`, which keeps the others as
/// `served` has them, and sums up what all of them use. The bodies of those that `before` does not know are in
/// `files` of `content`.
fn write_items<F: ContentFiles>(
    writing: &mut Digested<impl IndexRebuild>,
    mut making: Making<'_, F, impl ContentMarkup + PictureReader>,
    content: &F,
    (served, before, remade, files): (
        &impl ContentIndex,
        &Served,
        &BTreeSet<ContentId>,
        &BTreeMap<ContentId, PathBuf>,
    ),
) -> Result<Sum, RebuildError> {
    let mut sum = Sum::default();
    for placed in making.items() {
        let id = placed.0.id();
        let state = before.item(&id);
        if let Some(state) = state.filter(|_| !remade.contains(&id)) {
            sum.item(state);
            writing.keep(&id);
            continue;
        }
        let used = state.filter(|_| before.known.contains_key(&id));
        let text = if used.is_some() {
            served.get(&id)?.map_or_default(|item| item.body)
        } else {
            body(content, files, placed.0)?
        };
        let (item, made) = making.made(placed, text, used.map(|state| state.used.clone()))?;
        sum.item(&made.state);
        writing.put_item(&item, made)?;
    }
    Ok(sum)
}

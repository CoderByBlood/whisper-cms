//! The merge gate of the content index (research R10; FR-009, FR-010, SC-003; acceptance
//! scenarios of US3): from one commit, whatever the index held before and in whatever order its
//! items are written, a rebuild gives the same answers to every query.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::indexed::{present, present_folder};
use crate::site_repository;

use std::fs;
use std::path::PathBuf;

use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::GixRepositories;
use adapter_index::SiteIndex;
use adapter_markup::Markdown;
use adapter_policy::CedarEngine;
use application::configuration::load_site;
use application::content::{Formats, SiteRules};
use application::index::{
    CommitContent, ContentIndex, IndexBuild, IndexError, IndexRebuild, IndexSnapshot, IndexStore,
    IndexedItem, IndexedTerm, StoredContent, index_commit, snapshot, update,
};
use application::policy::load_policy;
use application::repository::{SiteRepositories, SiteRepository};
use domain::configuration::BranchName;
use domain::redirect::StoredRedirect;
use site_repository::{ONE, Site, assert_status, site_toml};
use testkit::fakes::FakeMetrics;

/// The status lines of the dated item `index`, every status in turn: a draft without a date,
/// published, published and sticky, scheduled, private, and scheduled and sticky, each dated but
/// the draft.
fn status(index: usize) -> String {
    let date = format!(
        "date = 2026-{:02}-{:02}T00:00:00Z\n",
        1 + index % 12,
        1 + index % 28
    );
    match index % 6 {
        0 => "status = \"draft\"\n".to_owned(),
        1 => format!("status = \"published\"\n{date}"),
        2 => format!("status = \"published\"\nsticky = true\n{date}"),
        3 => format!("status = \"scheduled\"\n{date}"),
        4 => format!("status = \"private\"\n{date}"),
        _ => format!("status = \"scheduled\"\nsticky = true\n{date}"),
    }
}

/// A post of `index`, of every status in turn (see [`status`]). Each but every fifth has
/// categories (`rust` naming `guides/rust` by its slug) and tags.
fn post(index: usize) -> Vec<u8> {
    let status = status(index);
    let categories = match index % 3 {
        0 => "[\"rust\"]",
        1 => "[\"guides\", \"news\"]",
        _ => "[\"news\"]",
    };
    let terms = if index.is_multiple_of(5) {
        String::new()
    } else {
        format!(
            "categories = {categories}\ntags = [\"t{}\", \"all\"]\n",
            index % 4
        )
    };
    format!("+++\ntitle = \"Post {index}\"\nauthor = \"ana\"\n{status}{terms}+++\nBody {index}\n")
        .into_bytes()
}

/// A page of a three-level tree, with `status` (such as `status: published`).
fn page(title: &str, parent: Option<&str>, status: &str) -> Vec<u8> {
    let parent = parent.map_or_else(String::new, |parent| format!("parent: {parent}\n"));
    format!("---\ntitle: {title}\nauthor: ana\n{parent}{status}\n---\n{title} body\n").into_bytes()
}

/// The categories of the site.
const CATEGORIES: &str = "[[terms]]\npath = \"guides\"\nname = \"Guides\"\n\n[[terms]]\npath = \"guides/rust\"\nname = \"Rust\"\n\n[[terms]]\npath = \"news\"\nname = \"News\"\ndescription = \"What is new.\"\n";

/// The site's types and fields (specs/013-custom-content-types): dated `recipes`, classified by
/// `cuisines`, and hierarchical `docs`.
const TYPES: &str = "\n[taxonomies.cuisines]\nname = \"Cuisines\"\nkinds = [\"recipes\"]\n\n\
    [types.recipes]\nname = \"Recipes\"\n\n[types.docs]\nname = \"Docs\"\nhierarchical = true\nbase = \"handbook\"\n\n\
    [fields.recipes.servings]\ntype = \"integer\"\nmin = 1\nqueryable = true\n\n\
    [fields.recipes.cuisine]\ntype = \"choice\"\nvalues = [\"thai\", \"french\"]\ndefault = \"thai\"\nqueryable = true\n\n\
    [fields.recipes.ingredients]\ntype = \"text\"\nlist = true\nqueryable = true\n\n\
    [fields.recipes.cooked_on]\ntype = \"date\"\nqueryable = true\n\n\
    [fields.docs.version]\ntype = \"decimal\"\nqueryable = true\n\n\
    [fields.docs.see_also]\ntype = \"reference\"\nlist = true\nkinds = [\"docs\"]\n";

/// A recipe of `index`, of every status in turn (see [`status`]), with custom fields, every
/// third without `cuisine`, and a cuisine.
fn recipe(index: usize) -> Vec<u8> {
    let status = status(index);
    let cuisine = match index % 3 {
        0 => "",
        1 => "cuisine = \"thai\"\n",
        _ => "cuisine = \"french\"\n",
    };
    format!(
        "+++\ntitle = \"Recipe {index}\"\nauthor = \"ana\"\n{status}cuisines = [\"c{}\"]\n\
         [fields]\nservings = {}\n{cuisine}ingredients = [\"salt\", \"i{}\"]\n\
         cooked_on = 2025-{:02}-01T00:00:00Z\n+++\nRecipe body {index}\n",
        index % 3,
        1 + index % 5,
        index % 4,
        1 + index % 12,
    )
    .into_bytes()
}

/// Settings that change every category's address and redirect one, for a later commit
/// (specs/015-redirects).
const MOVED: &str = "\n[permalinks]\ncategory_base = \"topics\"\n\n\
    [[redirects]]\nfrom = \"/news/\"\nto = \"/topics/news/\"\nbelow = true\n";

/// The content of a site: posts in two folders, pages under one another, the categories, and
/// recipes and docs with fields, with the site configuration declaring them, and `settings`.
fn content(posts: usize, settings: &str) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = (0..posts / 2)
        .map(|index| (format!("content/recipes/r{index}.md"), recipe(index)))
        .collect();
    files.push((
        "site.toml".to_owned(),
        format!("{}{TYPES}{settings}", site_toml(ONE)).into_bytes(),
    ));
    files.push((
        "content/docs/start.md".to_owned(),
        b"+++\ntitle = \"Start\"\nauthor = \"ana\"\nstatus = \"published\"\n[fields]\nversion = 1.5\n+++\nStart\n"
            .to_vec(),
    ));
    files.push((
        "content/docs/start/next.md".to_owned(),
        b"+++\ntitle = \"Next\"\nauthor = \"ana\"\nparent = \"start\"\nstatus = \"scheduled\"\ndate = 2027-01-01T00:00:00Z\n[fields]\nsee_also = [\"docs/start\"]\n+++\nNext\n"
            .to_vec(),
    ));
    files.extend((0..posts).map(|index| {
        (
            format!("content/posts/{}/p{index}.md", index % 2),
            post(index),
        )
    }));
    files.push((
        "content/pages/docs.md".to_owned(),
        page(
            "Docs",
            None,
            "status: published\ndate: 2026-02-01T00:00:00Z",
        ),
    ));
    files.push((
        "content/pages/docs/guide.md".to_owned(),
        page(
            "Guide",
            Some("docs"),
            "status: scheduled\ndate: 2027-01-01T00:00:00Z",
        ),
    ));
    files.push((
        "content/pages/docs/guide/start.md".to_owned(),
        page("Start", Some("docs/guide"), "status: published"),
    ));
    files.push((
        "content/pages/about.md".to_owned(),
        page("About", None, "status: private"),
    ));
    files.push((
        "content/taxonomies/categories.toml".to_owned(),
        CATEGORIES.as_bytes().to_vec(),
    ));
    files
}

fn commit(site: &Site, files: &[(String, Vec<u8>)]) {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    site.commit("main", &files);
    assert_status(&site.pull(&[]), 0);
}

fn rebuild(site: &Site) {
    assert_status(&site.whisper(&["rebuild-index"], &[], None), 0);
}

/// The snapshot of the site's index, with the file closed again afterwards.
fn snapshot_of(site: &Site) -> IndexSnapshot {
    let index = present(site).open().unwrap();
    snapshot(&index).unwrap()
}

/// The index's items, in identity order, and its terms, in order.
fn items(
    site: &Site,
) -> (
    IndexBuild,
    Vec<(IndexedItem, StoredContent)>,
    Vec<IndexedTerm>,
) {
    let index = present(site).open().unwrap();
    let taken = snapshot(&index).unwrap();
    let items = taken
        .items
        .into_iter()
        .zip(taken.contents)
        .map(|((_, item), content)| (item.unwrap(), content.unwrap()))
        .collect();
    let terms = taken.terms.into_iter().map(|(term, _)| term).collect();
    (index.build().clone(), items, terms)
}

/// The redirects of `taken`, each found by its address too: the one declared, and from the old
/// address of each of the 3 categories.
fn redirects(taken: &IndexSnapshot) -> Vec<StoredRedirect> {
    let redirects: Vec<StoredRedirect> = taken
        .redirects
        .iter()
        .map(|(redirect, found)| {
            assert_eq!(found.as_ref(), Some(redirect));
            redirect.clone()
        })
        .collect();
    let declared = redirects.iter().filter(|r| r.declared().is_some());
    assert_eq!((declared.count(), redirects.len()), (1, 4));
    redirects
}

/// Writes `items`, `terms`, and `redirects` as `build` into a new index at `folder`, in the order
/// given, with the addresses of the items and terms, then those of the listings.
fn written(
    folder: PathBuf,
    build: &IndexBuild,
    items: &[(IndexedItem, StoredContent)],
    terms: &[IndexedTerm],
    redirects: &[StoredRedirect],
) -> IndexSnapshot {
    use domain::address::Target;
    let index = SiteIndex::new(folder);
    let mut rebuild = index.rebuild(&build.types).unwrap();
    for (item, content) in items {
        rebuild.put(item, None).unwrap();
        rebuild.put_content(&item.item.id(), content).unwrap();
    }
    for term in terms {
        rebuild.put_term(term).unwrap();
    }
    let addresses = build.addresses();
    let named = items
        .iter()
        .filter_map(|(item, _)| {
            item.address
                .clone()
                .map(|address| (address, Target::Item(item.item.id())))
        })
        .chain(
            terms
                .iter()
                .map(|term| (term.address.clone(), Target::Term(term.term.id().clone()))),
        )
        .chain(build.types.kinds().filter_map(|kind| {
            addresses
                .listing(kind)
                .map(|address| (address, Target::Listing(kind)))
        }));
    for (address, target) in named {
        rebuild.put_address(&address, &target).unwrap();
    }
    for redirect in redirects {
        rebuild.put_redirect(redirect).unwrap();
    }
    rebuild.commit(build).unwrap();
    snapshot(&index.open().unwrap()).unwrap()
}

#[test]
fn every_starting_state_rebuilds_to_the_same_index() {
    let site = Site::new(ONE);
    commit(&site, &content(20, ""));
    rebuild(&site);
    let older = snapshot_of(&site);
    commit(&site, &content(40, MOVED));
    // Over the index of an older commit.
    rebuild(&site);
    let expected = snapshot_of(&site);
    assert_ne!(expected, older);
    // Posts, then recipes; pages, then docs.
    let counts: Vec<usize> = expected
        .dated
        .iter()
        .map(|(_, items)| items.len())
        .collect();
    assert_eq!(counts, [40, 20]);
    let trees: Vec<usize> = expected.trees.iter().map(|(_, tree)| tree.len()).collect();
    assert_eq!(trees, [3, 2]);
    assert!(expected.items.iter().any(|(_, item)| {
        item.as_ref()
            .is_some_and(|item| item.item.details().fields.len() == 4)
    }));
    // `guides`, `guides/rust`, and `news`, then `all` and `t0` to `t3`, then `c0` to `c2`; and
    // archives and filters that hold visible posts, and archives that hold visible recipes.
    assert_eq!(expected.terms.len(), 11);
    assert!(expected.archives.iter().any(|(_, archives, filters)| {
        archives.iter().any(|(_, kinds)| !kinds[0].is_empty())
            && archives.iter().any(|(_, kinds)| !kinds[3].is_empty())
            && filters.iter().any(|(_, posts)| !posts.is_empty())
    }));
    // Addresses that name something, and an author with visible posts and recipes
    // (specs/014-permalinks-url-resolution).
    assert!(
        expected
            .addresses
            .iter()
            .filter(|(_, target)| target.is_some())
            .count()
            > 40
    );
    assert!(expected.authors.iter().any(|(_, by_kind)| {
        by_kind.len() >= 2 && by_kind.iter().all(|(_, _, items)| !items.is_empty())
    }));
    assert_eq!(older.redirects, []);
    let mut redirects = redirects(&expected);
    // From nothing: the folder deleted.
    fs::remove_dir_all(site.work.join("site").join("index")).unwrap();
    rebuild(&site);
    assert_eq!(snapshot_of(&site), expected);
    // Over a damaged file.
    let file = present_folder(&site).join("meta.json");
    fs::write(file, b"damaged beyond repair").unwrap();
    assert!(matches!(
        present(&site).open(),
        Err(IndexError::Damaged { .. })
    ));
    rebuild(&site);
    assert_eq!(snapshot_of(&site), expected);
    // Over an index of another schema version, which must be rebuilt before it is read.
    let (build, items, terms) = items(&site);
    let other = IndexBuild {
        schema_version: build.schema_version + 1,
        ..build.clone()
    };
    {
        let index = present(&site);
        let mut rebuild = index.rebuild(&other.types).unwrap();
        for (item, _) in &items {
            rebuild.put(item, None).unwrap();
        }
        rebuild.commit(&other).unwrap();
        let stale = index.open().unwrap_err();
        assert!(matches!(stale, IndexError::Stale { .. }));
        assert!(stale.to_string().contains("whisper rebuild-index"));
    }
    rebuild(&site);
    assert_eq!(snapshot_of(&site), expected);
    // With the items and terms written in reverse and in a shuffled order.
    let mut reversed = items.clone();
    reversed.reverse();
    let mut backwards = terms.clone();
    backwards.reverse();
    redirects.reverse();
    assert_eq!(
        written(
            site.work.join("reversed"),
            &build,
            &reversed,
            &backwards,
            &redirects
        ),
        expected
    );
    let mut shuffled = items;
    let count = shuffled.len();
    for at in 0..count {
        shuffled.swap(at, (at * 7 + 3) % count);
    }
    assert_eq!(
        written(
            site.work.join("shuffled"),
            &build,
            &shuffled,
            &terms,
            &redirects
        ),
        expected
    );
}

/// Updates the index of `site` to its last commit, and checks that it is what a rebuild of that commit gives, in a new
/// folder called `name`: every answer to every query, the state of each record, and the former addresses. Gives how
/// many records were written, and whether all was built again.
fn updated(site: &Site, name: &str) -> (u64, bool) {
    let top = site.work.join("site").join("repository");
    let metrics = FakeMetrics::default();
    let (configuration, _) = load_site(&TomlFiles, &metrics, &top).unwrap();
    let repository = GixRepositories::default().open(&top).unwrap().unwrap();
    let main = BranchName::new("main").unwrap();
    let commit = repository.head(&main).unwrap().unwrap();
    let content = CommitContent::new(&repository, commit);
    let formats = Formats {
        front_matter: &DocumentFrontMatter,
        markup: &Markdown,
    };
    let rules = SiteRules::of(&configuration);
    let policy = load_policy(&TomlFiles, &CedarEngine, &metrics, &top).unwrap();
    let policy = Some(&policy.set);
    let index = present(site);
    let served = index.open().unwrap();
    let stores = (&index, &served);
    let updated = update(
        &content, &TomlFiles, formats, stores, &metrics, rules, policy,
    )
    .unwrap();
    index.tidy().unwrap();
    let whole = SiteIndex::new(site.work.join(name));
    index_commit(
        &content, &TomlFiles, formats, &whole, &metrics, rules, policy,
    )
    .unwrap();
    let (there, whole) = (index.open().unwrap(), whole.open().unwrap());
    assert_eq!(snapshot(&there).unwrap(), snapshot(&whole).unwrap());
    assert_eq!(there.states().unwrap(), whole.states().unwrap());
    assert_eq!(there.former().unwrap(), whole.former().unwrap());
    (updated.written, updated.rebuilt)
}

#[test]
fn an_updated_index_is_that_of_a_rebuild() {
    let site = Site::new(ONE);
    let mut files = content(40, MOVED);
    commit(&site, &files);
    rebuild(&site);
    // Nothing differs.
    commit(&site, &files);
    assert_eq!(updated(&site, "same"), (0, false));
    let text = |files: &mut Vec<(String, Vec<u8>)>, path: &str, text: Vec<u8>| {
        files.retain(|(each, _)| each != path);
        if !text.is_empty() {
            files.push((path.to_owned(), text));
        }
    };
    // A post that is another, one that is gone, a new one, a recipe with other fields, and a page above others.
    text(&mut files, "content/posts/1/p1.md", post(2));
    text(&mut files, "content/posts/0/p2.md", Vec::new());
    text(&mut files, "content/posts/0/new.md", post(8));
    text(&mut files, "content/recipes/r1.md", recipe(4));
    let private = "status: private\ndate: 2026-02-01T00:00:00Z";
    text(
        &mut files,
        "content/pages/docs.md",
        page("Hidden", None, private),
    );
    commit(&site, &files);
    let (written, rebuilt) = updated(&site, "content");
    assert!(written > 5 && !rebuilt, "{written}, {rebuilt}");
    // A term with one below it.
    let renamed = CATEGORIES.replace("name = \"Guides\"", "name = \"Manuals\"");
    text(
        &mut files,
        "content/taxonomies/categories.toml",
        renamed.into_bytes(),
    );
    commit(&site, &files);
    let (written, _) = updated(&site, "terms");
    assert!(written > 0);
    // Other settings build all of it again.
    commit(&site, &content(20, ""));
    assert!(updated(&site, "settings").1);
}

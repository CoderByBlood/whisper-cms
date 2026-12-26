//! `whisper taxonomy list`: every taxonomy of the content index and its terms, with how many items
//! hold each and how many of those visitors see at a moment
//! (specs/012-taxonomies/contracts/whisper-cli.md).

use std::fmt::Write as _;

use application::content::SiteRules;
use application::telemetry::Metrics;
use application::visibility::{ListedTaxonomy, ListedTerm, TermListing, list_terms};
use domain::configuration::TimeZoneName;
use domain::content::{ContentKind, Taxonomy, TermDescription};

use crate::cli::ContentListArgs;
use crate::content_list::{Refusal, in_zone, listed};
use crate::report::ExitStatus;

/// `whisper taxonomy list`.
pub fn run(args: &ContentListArgs, metrics: &impl Metrics) -> ExitStatus {
    listed(
        &args.instance,
        args.at.as_deref(),
        args.format,
        metrics,
        |store, commit, (site, components), moment| {
            list_terms(
                store,
                commit,
                SiteRules::of(site).with_components(components),
                moment,
            )
            .map_err(Refusal::from)
        },
        human,
        json,
    )
}

/// How a taxonomy is described after its name: `hierarchical`, and its kinds unless it
/// classifies posts only.
fn traits(taxonomy: &Taxonomy) -> String {
    let mut traits = String::new();
    if taxonomy.hierarchical() {
        traits.push_str(", hierarchical");
    }
    let kinds: Vec<&str> = taxonomy.kinds().iter().map(ContentKind::folder).collect();
    if kinds != ["posts"] {
        let _ = write!(traits, ", {}", kinds.join(" and "));
    }
    traits
}

/// `count` items of `kind`, of which `visible` are visible: `2 posts (1 visible)`.
fn counted(kind: ContentKind, count: u64, visible: u64) -> String {
    let noun = match (kind, count) {
        (ContentKind::Post, 1) => "post",
        (ContentKind::Post, _) => "posts",
        (ContentKind::Page, 1) => "page",
        (ContentKind::Page, _) => "pages",
        (ContentKind::Custom(_), _) => kind.folder(),
    };
    format!("{count} {noun} ({visible} visible)")
}

/// The label of `term`: its last slug, indented two spaces a level.
fn label(term: &ListedTerm) -> String {
    let path = term.term.id().path();
    format!("{}{}", "  ".repeat(path.depth()), path.last())
}

/// The human listing.
fn human(listing: &TermListing, zone: &TimeZoneName) -> String {
    let terms = || listing.taxonomies.iter().flat_map(|t| &t.terms);
    let labels = terms().map(|t| label(t).chars().count()).max().unwrap_or(0);
    let names = terms()
        .map(|t| t.term.name().as_str().chars().count())
        .max()
        .unwrap_or(0);
    let mut text = format!("moment: {}\n", in_zone(listing.moment, zone));
    for ListedTaxonomy { taxonomy, terms } in &listing.taxonomies {
        let _ = write!(
            text,
            "\n{} ({}{})\n",
            taxonomy.slug(),
            taxonomy.name().as_str(),
            traits(taxonomy)
        );
        if terms.is_empty() {
            text.push_str("  (no terms)\n");
        }
        for term in terms {
            let counts: Vec<String> = taxonomy
                .kinds()
                .iter()
                .map(|kind| match kind {
                    ContentKind::Post => counted(*kind, term.posts, term.visible_posts),
                    ContentKind::Page => counted(*kind, term.pages, term.visible_pages),
                    ContentKind::Custom(slug) => {
                        let found = term.custom.get(slug).copied().unwrap_or_default();
                        counted(*kind, found.total, found.visible)
                    }
                })
                .collect();
            let undefined = if term.term.is_defined() {
                ""
            } else {
                "  undefined"
            };
            let line = format!(
                "{:<labels$}  {:<names$}  {}{undefined}",
                label(term),
                term.term.name().as_str(),
                counts.join(", "),
            );
            let _ = writeln!(text, "{}", line.trim_end());
        }
    }
    text
}

/// The JSON listing.
fn json(listing: &TermListing) -> serde_json::Value {
    let term = |term: &ListedTerm| {
        serde_json::json!({
            "path": term.term.id().path().as_str(),
            "name": term.term.name().as_str(),
            "description": term.term.description().map(TermDescription::as_str),
            "defined": term.term.is_defined(),
            "posts": term.posts,
            "pages": term.pages,
            "visible_posts": term.visible_posts,
            "visible_pages": term.visible_pages,
            "custom": term
                .custom
                .iter()
                .map(|(slug, counted)| {
                    (
                        slug.to_string(),
                        serde_json::json!({"total": counted.total, "visible": counted.visible}),
                    )
                })
                .collect::<serde_json::Map<_, _>>(),
        })
    };
    let taxonomy = |listed: &ListedTaxonomy| {
        let taxonomy = &listed.taxonomy;
        serde_json::json!({
            "slug": taxonomy.slug().as_str(),
            "name": taxonomy.name().as_str(),
            "hierarchical": taxonomy.hierarchical(),
            "kinds": taxonomy.kinds().iter().map(ContentKind::folder).collect::<Vec<_>>(),
            "terms": listed.terms.iter().map(term).collect::<Vec<_>>(),
        })
    };
    serde_json::json!({
        "outcome": "listed",
        "commit": listing.commit.as_str(),
        "moment": listing.moment.to_string(),
        "taxonomies": listing.taxonomies.iter().map(taxonomy).collect::<Vec<_>>(),
    })
}

//! What crawlers may read (specs/038-sitemaps-discovery research R10).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::configuration::{CrawlerName, CrawlerPath, CrawlerRules, Rules};
use crate::policy::ExtensionId;

/// The server's own addresses, which no crawler has to read.
const OWN: &str = "/_whisper/";

/// The longest `robots.txt`: every crawler reads as much (RFC 9309, section 2.5).
const MAX: usize = 500 * 1024;

/// `robots.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Robots {
    /// Its text, always shorter than 500 KiB.
    pub text: String,
    /// What it forbids to a crawler, or to all with `None`, because of extensions.
    pub added: Vec<(Option<CrawlerName>, CrawlerPath)>,
    /// The rules of extensions that are not in it.
    pub left_out: Vec<RuleLeftOut>,
}

/// A rule of an extension that `robots.txt` does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleLeftOut {
    /// Whose it is.
    pub extension: ExtensionId,
    /// The crawler that it is for; `None` when it is for all.
    pub crawler: Option<CrawlerName>,
    /// What the crawler may not read.
    pub path: CrawlerPath,
    /// Why it is not there.
    pub reason: WhyLeftOut,
}

/// Why `robots.txt` does not have a rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WhyLeftOut {
    /// It would shut out all crawlers.
    Everyone,
    /// It could take away what the owner allows with this path.
    Allowed(CrawlerPath),
    /// The file would become too long.
    TooLong,
}

/// What `robots.txt` says, by crawler.
struct Groups<'a> {
    all: Said<'a>,
    named: BTreeMap<&'a CrawlerName, Said<'a>>,
    /// At least as many bytes as it takes to write them.
    length: usize,
}

/// What it says of one crawler.
#[derive(Clone, Default)]
struct Said<'a> {
    allow: BTreeSet<&'a str>,
    disallow: BTreeSet<&'a str>,
}

impl<'a> Said<'a> {
    fn of(rules: &'a Rules) -> Self {
        Self {
            allow: rules.allow().iter().map(CrawlerPath::as_str).collect(),
            disallow: rules.disallow().iter().map(CrawlerPath::as_str).collect(),
        }
    }

    /// The lines with the rules of this and of `all`.
    fn write(&self, all: &Self, text: &mut String) {
        for (word, own, others) in [
            ("Allow", &self.allow, &all.allow),
            ("Disallow", &self.disallow, &all.disallow),
        ] {
            for path in own.union(others) {
                // Writing into a `String` cannot fail.
                let _ = writeln!(text, "{word}: {path}");
            }
        }
    }
}

impl<'a> Groups<'a> {
    /// What the owner says with `rules`.
    fn of(rules: &'a CrawlerRules) -> Self {
        let mut all = Said::of(rules.all());
        all.disallow.insert(OWN);
        let named = { rules.named().iter() }.map(|(name, rules)| (name, Said::of(rules)));
        let groups = Self {
            all,
            named: named.collect(),
            length: 0,
        };
        Self {
            length: groups.text().len(),
            ..groups
        }
    }

    fn text(&self) -> String {
        let mut text = "User-agent: *\n".to_owned();
        self.all.write(&self.all, &mut text);
        for (name, said) in &self.named {
            let _ = write!(text, "\nUser-agent: {name}\n");
            said.write(&self.all, &mut text);
        }
        text
    }

    /// Whether it says that `crawler`, or everyone, may not read `path`.
    fn forbids(&self, crawler: Option<&CrawlerName>, path: &str) -> bool {
        let own = crawler.and_then(|name| self.named.get(name));
        let mut said = own.into_iter().chain([&self.all]);
        said.any(|said| said.disallow.contains(path))
    }

    /// Adds that `crawler`, or everyone, may not read `path`, unless the file would have `most` bytes or more.
    fn forbid(&mut self, crawler: Option<&'a CrawlerName>, path: &'a str, most: usize) -> bool {
        let line = |path: &str| "Disallow: \n".len() + path.len();
        let own = crawler.and_then(|name| self.named.get(name));
        let more = match (crawler, own) {
            (None, _) => line(path) * (self.named.len() + 1),
            (Some(_), Some(_)) => line(path),
            // One that had no rules of its own gets those for all beside this.
            (Some(name), None) => {
                let all = self.all.allow.iter().chain(&self.all.disallow);
                let repeated: usize = all.map(|path| line(path)).sum();
                "\nUser-agent: \n".len() + name.as_str().len() + repeated + line(path)
            }
        };
        let fits = self.length + more < most;
        if fits {
            self.length += more;
            let said = match crawler {
                None => &mut self.all,
                Some(name) => self.named.entry(name).or_default(),
            };
            said.disallow.insert(path);
        }
        fits
    }
}

/// The path that `rules` of the owner allow, to `crawler` or to anyone, and that a rule against `path` could take
/// away again. One for everyone is repeated for each crawler with a name, so what is allowed to any of them counts.
fn allowed(
    rules: &CrawlerRules,
    crawler: Option<&CrawlerName>,
    path: &CrawlerPath,
) -> Option<CrawlerPath> {
    let named = rules.named().iter();
    let named = named.filter(|(name, _)| crawler.is_none_or(|crawler| crawler == *name));
    let all = std::iter::once(rules.all()).chain(named.map(|(_, rules)| rules));
    let mut allowed = all.flat_map(Rules::allow);
    allowed
        .find(|allowed| !path.is_apart_from(allowed))
        .cloned()
}

/// `robots.txt` of a site whose owner has these `rules`, with those that the extensions `declared`, in their order,
/// and whose sitemap is at `sitemap`, its complete address, if it has one. Extensions can only forbid, and nothing
/// that the owner allows (FR-036).
///
/// ```
/// # use domain::{configuration::CrawlerRules, discovery::robots};
/// let text = robots(&CrawlerRules::default(), &[], Some("https://example.com/sitemap.xml")).text;
/// assert!(text.ends_with("\n\nSitemap: https://example.com/sitemap.xml\n"));
/// ```
#[must_use]
pub fn robots(
    rules: &CrawlerRules,
    declared: &[(&ExtensionId, &CrawlerRules)],
    sitemap: Option<&str>,
) -> Robots {
    let sitemap = sitemap.map(|address| format!("\nSitemap: {address}\n"));
    let end = sitemap.unwrap_or_default();
    let most = MAX.saturating_sub(end.len());
    let mut groups = Groups::of(rules);
    let (mut added, mut left_out) = (Vec::new(), Vec::new());
    for (extension, declared) in declared {
        let named = { declared.named().iter() }.map(|(name, rules)| (Some(name), rules));
        let each = std::iter::once((None, declared.all())).chain(named);
        let each =
            each.flat_map(|(name, rules)| rules.disallow().iter().map(move |one| (name, one)));
        for (crawler, path) in each {
            let reason = if crawler.is_none() && path.is_everything() {
                Some(WhyLeftOut::Everyone)
            } else if let Some(allowed) = allowed(rules, crawler, path) {
                Some(WhyLeftOut::Allowed(allowed))
            } else if groups.forbids(crawler, path.as_str()) {
                None
            } else if groups.forbid(crawler, path.as_str(), most) {
                added.push((crawler.cloned(), path.clone()));
                None
            } else {
                Some(WhyLeftOut::TooLong)
            };
            left_out.extend(reason.map(|reason| RuleLeftOut {
                extension: (*extension).clone(),
                crawler: crawler.cloned(),
                path: path.clone(),
                reason,
            }));
        }
    }
    Robots {
        text: groups.text() + &end,
        added,
        left_out,
    }
}

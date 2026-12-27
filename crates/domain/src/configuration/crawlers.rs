//! What an owner, or an extension, says that crawlers may read: the `[robots]` table
//! (specs/038-sitemaps-discovery data-model.md, research R10).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::hash::{Hash, Hasher};

/// What a crawler calls itself, such as `GPTBot`. Two names that differ only in capitals are the same.
#[derive(Clone, Debug, Eq)]
pub struct CrawlerName(String);

impl CrawlerName {
    /// The longest name.
    pub const MAX: usize = 64;

    /// The crawler called `name`: 1 to 64 letters, `_`, and `-`. `None` if it is no such name.
    #[must_use]
    pub fn new(name: &str) -> Option<Self> {
        let fits = (1..=Self::MAX).contains(&name.len());
        let good = |byte: u8| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'-');
        (fits && name.bytes().all(good)).then(|| Self(name.to_owned()))
    }

    /// The name, as it was written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The bytes by which names are compared.
    fn bytes(&self) -> impl Iterator<Item = u8> {
        self.0.bytes().map(|byte| byte.to_ascii_lowercase())
    }
}

impl PartialEq for CrawlerName {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl PartialOrd for CrawlerName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CrawlerName {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bytes().cmp(other.bytes())
    }
}

impl Hash for CrawlerName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bytes().for_each(|byte| state.write_u8(byte));
    }
}

impl fmt::Display for CrawlerName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Which addresses a rule is about: those that begin with it. `*` stands for anything, and `$` for the end.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CrawlerPath(String);

impl CrawlerPath {
    /// The longest path.
    pub const MAX: usize = 500;

    /// The addresses at `path`, which begins with `/` and has at most 500 visible ASCII characters without `#`,
    /// and `$` only at its end. `None` if it is no such path.
    #[must_use]
    pub fn new(path: &str) -> Option<Self> {
        let begin = path.strip_suffix('$').unwrap_or(path);
        let good = |byte: u8| byte.is_ascii_graphic() && !matches!(byte, b'#' | b'$');
        let fits = path.starts_with('/') && path.len() <= Self::MAX;
        (fits && begin.bytes().all(good)).then(|| Self(path.to_owned()))
    }

    /// The path, as it was written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether every address is at it.
    #[must_use]
    pub fn is_everything(&self) -> bool {
        let open = self.0.strip_suffix("*$").unwrap_or(&self.0);
        open.trim_end_matches('*') == "/"
    }

    /// Whether it is sure that no address is both at it and at `other`.
    #[must_use]
    pub fn is_apart_from(&self, other: &Self) -> bool {
        let plain = |path: &Self| !path.0.contains(['*', '$']);
        let within = self.0.starts_with(&other.0) || other.0.starts_with(&self.0);
        plain(self) && plain(other) && !within
    }
}

impl fmt::Display for CrawlerPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a crawler may read, and what not. The longest path that an address is at decides, and of two that are
/// equally long the allowed one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rules {
    allow: BTreeSet<CrawlerPath>,
    disallow: BTreeSet<CrawlerPath>,
}

impl Rules {
    /// The most paths of both sorts together.
    pub const MAX: usize = 100;

    /// The rules that allow and disallow these paths; `None` for more than 100.
    #[must_use]
    pub fn new(allow: BTreeSet<CrawlerPath>, disallow: BTreeSet<CrawlerPath>) -> Option<Self> {
        (allow.len() + disallow.len() <= Self::MAX).then_some(Self { allow, disallow })
    }

    /// What the crawler may read although something shorter is disallowed.
    #[must_use]
    pub const fn allow(&self) -> &BTreeSet<CrawlerPath> {
        &self.allow
    }

    /// What it may not read.
    #[must_use]
    pub const fn disallow(&self) -> &BTreeSet<CrawlerPath> {
        &self.disallow
    }

    /// Whether they say nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.allow.is_empty() && self.disallow.is_empty()
    }
}

/// Why rules are not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrawlerRulesError {
    /// More than 100 crawlers have rules of their own.
    TooManyNamed,
    /// Written out they are longer than 200 KiB.
    TooLong,
}

/// The rules for all crawlers, and for those with a name. The former hold for the latter as well.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CrawlerRules {
    all: Rules,
    named: BTreeMap<CrawlerName, Rules>,
}

impl CrawlerRules {
    /// The most crawlers with rules of their own.
    pub const MAX_NAMED: usize = 100;
    /// The most bytes that the rules have in `robots.txt`, where those for all are repeated for each name.
    pub const MAX_WRITTEN: usize = 200 * 1024;

    /// The rules for `all` crawlers, and those of the `named` ones.
    ///
    /// # Errors
    ///
    /// [`CrawlerRulesError`].
    pub fn new(all: Rules, named: BTreeMap<CrawlerName, Rules>) -> Result<Self, CrawlerRulesError> {
        let rules = Self { all, named };
        if rules.named.len() > Self::MAX_NAMED {
            Err(CrawlerRulesError::TooManyNamed)
        } else if crate::discovery::robots(&rules, &[], None).text.len() > Self::MAX_WRITTEN {
            Err(CrawlerRulesError::TooLong)
        } else {
            Ok(rules)
        }
    }

    /// The table `[discovery]` of a manifest with what no crawler may read, and one for each crawler with a name;
    /// nothing if they say nothing. What they allow is not in it, as extensions can only forbid.
    #[must_use]
    pub fn to_toml(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        // No path has a character that a string of TOML cannot hold but for these two.
        let quoted = |path: &CrawlerPath| {
            let path = path.0.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{path}\"")
        };
        let line = |rules: &Rules| {
            let paths: Vec<_> = rules.disallow.iter().map(quoted).collect();
            format!("disallow = [{}]\n", paths.join(", "))
        };
        let named = { self.named.iter() }
            .map(|(name, rules)| format!("\n[discovery.crawlers.{name}]\n{}", line(rules)));
        std::iter::once(format!("\n[discovery]\n{}", line(&self.all)))
            .chain(named)
            .collect()
    }

    /// Those for all crawlers.
    #[must_use]
    pub const fn all(&self) -> &Rules {
        &self.all
    }

    /// Those for single crawlers, beside the ones for all.
    #[must_use]
    pub const fn named(&self) -> &BTreeMap<CrawlerName, Rules> {
        &self.named
    }

    /// Whether they say nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.named.is_empty()
    }
}

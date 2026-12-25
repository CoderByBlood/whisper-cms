//! Permalink structures and the settings that shape a site's addresses
//! (specs/014-permalinks-url-resolution research R1).

use std::collections::BTreeSet;
use std::fmt;

use super::FrontPage;
use crate::configuration::InvalidValue;
use crate::content::{ContentKind, ContentTypes, Taxonomies, TaxonomySlug};

/// One literal segment of a structure, or a base: 1–100 ASCII lowercase letters, digits, and `-`,
/// and not four digits only, which is the shape of a year.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Segment(String);

impl Segment {
    /// The most characters a segment may have.
    pub const MAX: usize = 100;

    /// Checks a segment.
    ///
    /// ```
    /// # use domain::address::Segment;
    /// assert_eq!(Segment::new("category").map(|s| s.to_string()), Ok("category".to_owned()));
    /// assert!(Segment::new("2026").is_err());
    /// assert!(Segment::new("Blog").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::TooLong`] beyond [`Segment::MAX`], and
    /// [`InvalidValue::Malformed`] for any other character, or four digits only.
    pub fn new(value: &str) -> Result<Self, InvalidValue> {
        if value.is_empty() {
            Err(InvalidValue::Empty)
        } else if value.len() > Self::MAX {
            Err(InvalidValue::TooLong {
                max: Self::MAX,
                found: value.chars().count(),
            })
        } else if !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            Err(InvalidValue::Malformed {
                reason: "must hold only ASCII lowercase letters, digits, and `-`",
            })
        } else if value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit()) {
            Err(InvalidValue::Malformed {
                reason: "must not be four digits, which is the shape of a year",
            })
        } else {
            Ok(Self(value.to_owned()))
        }
    }

    /// The segment.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A token of a structure: a value of the item put into its address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Token {
    /// The year of its date, four digits, in the site's time zone.
    Year,
    /// The month of its date, two digits.
    Month,
    /// The day of its date, two digits.
    Day,
    /// Its slug.
    Slug,
    /// Its author's name.
    Author,
    /// The full path of its first category, or of the default category; posts only.
    Category,
}

impl Token {
    /// Every token, in the order they are listed in messages.
    pub const ALL: [Self; 6] = [
        Self::Year,
        Self::Month,
        Self::Day,
        Self::Slug,
        Self::Author,
        Self::Category,
    ];

    /// The token as written, such as `{year}`.
    #[must_use]
    pub const fn written(self) -> &'static str {
        match self {
            Self::Year => "{year}",
            Self::Month => "{month}",
            Self::Day => "{day}",
            Self::Slug => "{slug}",
            Self::Author => "{author}",
            Self::Category => "{category}",
        }
    }
}

/// One part of a structure: a literal segment or a token.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// A segment written as it is.
    Literal(Segment),
    /// A value of the item.
    Token(Token),
}

/// The pattern of a dated kind's addresses, such as `/{year}/{month}/{day}/{slug}/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Structure(Vec<Part>);

impl Structure {
    /// The most characters a written structure may have.
    pub const MAX: usize = 255;

    /// Parses a structure: `/`, then segments each followed by `/`, each a token or a literal
    /// [`Segment`]; `{slug}` exactly once and the last token; each token at most once; `{month}`
    /// after `{year}` and `{day}` after `{month}`.
    ///
    /// ```
    /// # use domain::address::Structure;
    /// assert!(Structure::parse("/{year}/{month}/{day}/{slug}/").is_ok());
    /// assert!(Structure::parse("/{year}/{month}/").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::BadStructure`] naming what is wrong.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        let bad = |reason: String| InvalidValue::BadStructure { reason };
        if text.chars().count() > Self::MAX {
            return Err(bad(format!(
                "must be at most {} characters long",
                Self::MAX
            )));
        }
        let inner = text
            .strip_prefix('/')
            .and_then(|rest| rest.strip_suffix('/'))
            .ok_or_else(|| bad("must start and end with `/`".to_owned()))?;
        let parts = inner
            .split('/')
            .map(|written| part(written).map_err(bad))
            .collect::<Result<Vec<_>, _>>()?;
        let tokens: Vec<Token> = parts
            .iter()
            .filter_map(|part| match part {
                Part::Token(token) => Some(*token),
                Part::Literal(_) => None,
            })
            .collect();
        let has = |token: Token| tokens.contains(&token);
        let before = |first: Token, second: Token| {
            tokens.iter().position(|t| *t == first) < tokens.iter().position(|t| *t == second)
        };
        if let Some(repeated) = tokens
            .iter()
            .enumerate()
            .find(|(at, token)| tokens.get(..*at).is_some_and(|seen| seen.contains(token)))
        {
            Err(bad(format!(
                "has `{}` more than once",
                repeated.1.written()
            )))
        } else if !has(Token::Slug) {
            Err(bad(
                "has no `{slug}`, so it cannot name each item".to_owned()
            ))
        } else if tokens.last() != Some(&Token::Slug) {
            Err(bad("must have `{slug}` as its last token".to_owned()))
        } else if has(Token::Month) && !(has(Token::Year) && before(Token::Year, Token::Month)) {
            Err(bad("needs `{year}` before `{month}`".to_owned()))
        } else if has(Token::Day) && !(has(Token::Month) && before(Token::Month, Token::Day)) {
            Err(bad("needs `{month}` before `{day}`".to_owned()))
        } else {
            Ok(Self(parts))
        }
    }

    /// The default structure of a dated type whose listing is at `/<base>/`: `/<base>/{slug}/`.
    #[must_use]
    pub fn under(base: Segment) -> Self {
        Self(vec![Part::Literal(base), Part::Token(Token::Slug)])
    }

    /// Its parts, in order.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        &self.0
    }

    /// Whether it has `token`.
    #[must_use]
    pub fn has(&self, token: Token) -> bool {
        self.0.contains(&Part::Token(token))
    }
}

impl Default for Structure {
    /// WordPress's "day and name": `/{year}/{month}/{day}/{slug}/`.
    fn default() -> Self {
        Self(
            [Token::Year, Token::Month, Token::Day, Token::Slug]
                .into_iter()
                .map(Part::Token)
                .collect(),
        )
    }
}

impl fmt::Display for Structure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let written: String = self
            .0
            .iter()
            .map(|part| match part {
                Part::Literal(segment) => format!("{segment}/"),
                Part::Token(token) => format!("{}/", token.written()),
            })
            .collect();
        write!(f, "/{written}")
    }
}

/// One written segment of a structure as a part, or why it is none.
fn part(written: &str) -> Result<Part, String> {
    if written.is_empty() {
        Err("has an empty segment".to_owned())
    } else if written.starts_with('{') && written.ends_with('}') {
        Token::ALL
            .into_iter()
            .find(|token| token.written() == written)
            .map(Part::Token)
            .ok_or_else(|| {
                let known: Vec<&str> = Token::ALL.iter().map(|t| t.written()).collect();
                format!(
                    "has an unknown token `{written}`; use one of {}",
                    known.join(", ")
                )
            })
    } else {
        Segment::new(written)
            .map(Part::Literal)
            .map_err(|error| format!("has a segment `{written}` that {error}"))
    }
}

/// How many items a numbered page holds: 1–100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PerPage(u8);

impl PerPage {
    /// The most items a page may hold.
    pub const MAX: u8 = 100;

    /// Checks a page size.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::OutOfRange`] outside 1–100.
    pub fn new(value: u64) -> Result<Self, InvalidValue> {
        u8::try_from(value)
            .ok()
            .filter(|value| (1..=Self::MAX).contains(value))
            .map(Self)
            .ok_or(InvalidValue::OutOfRange {
                min: 1,
                max: u64::from(Self::MAX),
            })
    }

    /// The page size.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for PerPage {
    /// Ten, as on WordPress.
    fn default() -> Self {
        Self(10)
    }
}

/// The site-wide permalink settings of `[permalinks]` in `site.toml` (research R1). A type's and
/// a taxonomy's own base are kept with their declarations.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Permalinks {
    /// The posts' structure.
    pub posts: Structure,
    /// The first segment of category archives.
    pub category_base: Segment,
    /// The first segment of tag archives.
    pub tag_base: Segment,
    /// The first segment of author archives.
    pub author_base: Segment,
    /// The segment before a page number.
    pub page_base: Segment,
    /// The segment before a date archive's year, or none.
    pub date_base: Option<Segment>,
    /// How many items each numbered page holds.
    pub per_page: PerPage,
    /// The segment that is the address of the search page; `None` when the site has no search
    /// (specs/030-site-search data-model.md). It is written as `[search]`.
    pub search: Option<Segment>,
    /// The segment after a page's address that names its feed; `None` when the site has no feeds
    /// (specs/031-feeds data-model.md). It is written as `[feeds]`.
    pub feeds: Option<Segment>,
    /// The pages at the home address and at that of the latest posts, if the site names them
    /// (specs/032-default-theme data-model.md). It is written as `[front_page]`.
    pub front: Option<FrontPage>,
}

impl Default for Permalinks {
    /// WordPress's defaults: `/{year}/{month}/{day}/{slug}/`, `category`, `tag`, `author`, no
    /// date base, `page`, and 10 items a page; a search at `search`, and feeds at `feed`.
    fn default() -> Self {
        let segment = |text: &str| Segment(text.to_owned());
        Self {
            posts: Structure::default(),
            category_base: segment("category"),
            tag_base: segment("tag"),
            author_base: segment("author"),
            page_base: segment("page"),
            date_base: None,
            per_page: PerPage::default(),
            search: Some(segment("search")),
            feeds: Some(segment("feed")),
            front: None,
        }
    }
}

impl Permalinks {
    /// Checks the settings against the site's types and taxonomies: no two bases are equal,
    /// counting each type's listing and each declared taxonomy's archive base, and each type
    /// without a base has a slug that can be one.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::SameBase`] naming the two settings, and the errors of [`Segment::new`]
    /// for a type's slug that cannot be its base.
    pub fn check(&self, types: &ContentTypes, taxonomies: &Taxonomies) -> Result<(), InvalidValue> {
        types
            .declared()
            .try_for_each(|declared| Segment::new(declared.base_name()).map(drop))?;
        match self.clash(types, taxonomies) {
            Some((first, second)) => Err(InvalidValue::SameBase { first, second }),
            None => Ok(()),
        }
    }

    /// The first two settings, by name, that give the same base, if any: of these settings, of
    /// the declared `types` (each its own base or its slug), and of the declared `taxonomies`.
    ///
    /// ```
    /// # use domain::address::{Permalinks, Segment};
    /// # use domain::content::{ContentTypes, Taxonomies};
    /// let clashing = Permalinks {
    ///     tag_base: Segment::new("category")?,
    ///     ..Permalinks::default()
    /// };
    /// let (types, taxonomies) = (ContentTypes::default(), Taxonomies::default());
    /// assert_eq!(
    ///     clashing.clash(&types, &taxonomies),
    ///     Some(("permalinks.category_base".to_owned(), "permalinks.tag_base".to_owned()))
    /// );
    /// assert_eq!(Permalinks::default().clash(&types, &taxonomies), None);
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn clash(&self, types: &ContentTypes, taxonomies: &Taxonomies) -> Option<(String, String)> {
        let fixed = [
            ("permalinks.category_base", Some(&self.category_base)),
            ("permalinks.tag_base", Some(&self.tag_base)),
            ("permalinks.author_base", Some(&self.author_base)),
            ("permalinks.page_base", Some(&self.page_base)),
            ("permalinks.date_base", self.date_base.as_ref()),
            ("search.base", self.search.as_ref()),
            ("feeds.base", self.feeds.as_ref()),
        ]
        .into_iter()
        .filter_map(|(name, base)| base.map(|base| (name.to_owned(), base.as_str().to_owned())));
        let declared_types = types.declared().map(|declared| {
            (
                format!("types.{}.base", declared.kind().folder()),
                declared.base_name().to_owned(),
            )
        });
        let declared_taxonomies = taxonomies
            .iter()
            .filter(|taxonomy| !is_built_in(taxonomy.slug()))
            .map(|taxonomy| {
                (
                    format!("taxonomies.{}.base", taxonomy.slug()),
                    taxonomy.base_name().to_owned(),
                )
            });
        let all: Vec<(String, String)> = fixed
            .chain(declared_types)
            .chain(declared_taxonomies)
            .collect();
        let mut seen = BTreeSet::new();
        all.iter()
            .find(|(_, base)| !seen.insert(base.as_str()))
            .and_then(|(second, base)| {
                all.iter()
                    .find(|(_, other)| other == base)
                    .map(|(first, _)| (first.clone(), second.clone()))
            })
    }

    /// The first segment of `taxonomy`'s term archives: the category or tag base for the
    /// built-ins, and a declared taxonomy's own base, or its slug.
    #[must_use]
    pub fn taxonomy_base<'a>(
        &'a self,
        taxonomy: &'a TaxonomySlug,
        taxonomies: &'a Taxonomies,
    ) -> &'a str {
        if *taxonomy == TaxonomySlug::categories() {
            self.category_base.as_str()
        } else if *taxonomy == TaxonomySlug::tags() {
            self.tag_base.as_str()
        } else {
            taxonomies
                .iter()
                .find(|declared| declared.slug() == taxonomy)
                .map_or(taxonomy.as_str(), |declared| declared.base_name())
        }
    }

    /// The structure of a dated `kind`'s items: the posts' structure, a type's own, or
    /// `/<base>/{slug}/`; `None` for a hierarchical or undeclared kind.
    #[must_use]
    pub fn structure(&self, kind: ContentKind, types: &ContentTypes) -> Option<Structure> {
        match kind {
            ContentKind::Post => Some(self.posts.clone()),
            ContentKind::Page => None,
            ContentKind::Custom(_) => {
                types
                    .get(kind)
                    .filter(|t| !t.hierarchical())
                    .map(|declared| {
                        declared.permalink().cloned().unwrap_or_else(|| {
                            Structure(vec![
                                Part::Literal(Segment(declared.base_name().to_owned())),
                                Part::Token(Token::Slug),
                            ])
                        })
                    })
            }
        }
    }
}

/// Whether `slug` is a built-in taxonomy's.
fn is_built_in(slug: &TaxonomySlug) -> bool {
    *slug == TaxonomySlug::categories() || *slug == TaxonomySlug::tags()
}

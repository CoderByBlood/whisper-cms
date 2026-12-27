//! The files for crawlers and their addresses (specs/038-sitemaps-discovery contracts/http.md).

use std::num::NonZeroU32;

use crate::address::{Address, RequestPath};
use crate::configuration::BaseAddress;
use crate::content::{ContentKind, TaxonomySlug, TypeSlug};

/// The sitemap: the only file of a small one, or the list of the files of a large one.
const WHOLE: &str = "sitemap.xml";

/// What crawlers may not read.
const ROBOTS: &str = "robots.txt";

/// Where browsers look for an icon that no page names.
const ICON: &str = "favicon.ico";

/// Where `WordPress` has its sitemap.
const FORMER: &str = "wp-sitemap.xml";

/// A part of a large sitemap.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// The front page, the listings, and what extensions add.
    Site,
    /// The items of a kind.
    Items(ContentKind),
    /// The archives of a taxonomy's terms.
    Terms(TaxonomySlug),
    /// The archives of authors.
    Authors,
}

/// A file of the sitemap.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SitemapFile {
    /// `sitemap.xml`.
    Whole,
    /// One of the files that `sitemap.xml` lists when the sitemap is large.
    Part {
        /// What it has the addresses of.
        section: Section,
        /// Its number within the section, from 1.
        number: NonZeroU32,
    },
}

impl SitemapFile {
    /// Its name, which is its path below the base address.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Whole => WHOLE.to_owned(),
            Self::Part { section, number } => match section {
                Section::Site => format!("sitemap-site-{number}.xml"),
                Section::Items(kind) => format!("sitemap-items-{}-{number}.xml", kind.folder()),
                Section::Terms(taxonomy) => format!("sitemap-terms-{taxonomy}-{number}.xml"),
                Section::Authors => format!("sitemap-authors-{number}.xml"),
            },
        }
    }

    /// The file called `name`. Whether the site has it is not known here.
    fn named(name: &str) -> Option<Self> {
        if name == WHOLE {
            return Some(Self::Whole);
        }
        let part = name.strip_prefix("sitemap-")?.strip_suffix(".xml")?;
        let (section, number) = part.rsplit_once('-')?;
        let section = match section.split_once('-') {
            None if section == "site" => Some(Section::Site),
            None if section == "authors" => Some(Section::Authors),
            Some(("items", folder)) => kind(folder).map(Section::Items),
            Some(("terms", taxonomy)) => TaxonomySlug::new(taxonomy).ok().map(Section::Terms),
            _ => None,
        }?;
        // Only the way in which `name` writes it, so that a file has one address.
        let number = Some(number)
            .filter(|number| number.starts_with(|c: char| c.is_ascii_digit() && c != '0'))
            .and_then(|number| number.parse().ok())?;
        Some(Self::Part { section, number })
    }

    /// Its full address under `base`.
    ///
    /// ```
    /// # use domain::configuration::BaseAddress;
    /// # use domain::discovery::SitemapFile;
    /// let base = BaseAddress::parse("https://example.com/blog/")?;
    /// assert_eq!(SitemapFile::Whole.written(&base), "https://example.com/blog/sitemap.xml");
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn written(&self, base: &BaseAddress) -> String {
        let mut written = Address::of(vec![self.name()]).written(base);
        // A file's address has no `/` at its end.
        written.pop();
        written
    }
}

/// The kind whose items are in `folder`.
fn kind(folder: &str) -> Option<ContentKind> {
    [ContentKind::Post, ContentKind::Page]
        .into_iter()
        .find(|kind| kind.folder() == folder)
        .or_else(|| {
            TypeSlug::new(folder)
                .ok()
                .filter(|slug| !slug.is_reserved())
                .map(ContentKind::Custom)
        })
}

/// Which files for crawlers and browsers a site has, so that nothing else can be at their addresses.
/// Whether search engines may list the site changes nothing here.
///
/// ```
/// # use domain::discovery::{DiscoveryFile, DiscoveryFiles, SitemapFile};
/// let files = DiscoveryFiles { sitemap: true, top_of_host: false, icon: false };
/// assert!(files.has(&DiscoveryFile::Sitemap(SitemapFile::Whole)));
/// assert!(!files.has(&DiscoveryFile::Robots));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DiscoveryFiles {
    /// Whether it has a sitemap.
    pub sitemap: bool,
    /// Whether it is at the top of its host, where alone crawlers look for `robots.txt`.
    pub top_of_host: bool,
    /// Whether it has an icon.
    pub icon: bool,
}

impl DiscoveryFiles {
    /// Whether the site has `file`. Of a sitemap's file only that there is a sitemap.
    #[must_use]
    pub const fn has(self, file: &DiscoveryFile) -> bool {
        match file {
            DiscoveryFile::Sitemap(_) | DiscoveryFile::FormerSitemap => self.sitemap,
            DiscoveryFile::Robots => self.top_of_host,
            DiscoveryFile::Icon => self.top_of_host && self.icon,
        }
    }

    /// The file that the site has at the address with these `segments`, and that nothing else can take the place
    /// of: a redirect from `WordPress`'s addresses comes before ours.
    #[must_use]
    pub fn at(self, segments: &[String]) -> Option<DiscoveryFile> {
        let [name] = segments else {
            return None;
        };
        let file = DiscoveryFile::named(name).filter(|file| self.has(file));
        file.filter(|file| *file != DiscoveryFile::FormerSitemap)
    }
}

/// A file for crawlers, or an address that leads to one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiscoveryFile {
    /// A file of the sitemap.
    Sitemap(SitemapFile),
    /// `robots.txt`.
    Robots,
    /// `favicon.ico`, which leads to the site's icon.
    Icon,
    /// An address of `WordPress`'s sitemap, which leads to this one's.
    FormerSitemap,
}

impl DiscoveryFile {
    /// The file that `request` names, if it is written as a file's address is: one segment without a
    /// `/` at the end. Whether the site has it is not known here.
    ///
    /// ```
    /// # use domain::address::RequestPath;
    /// # use domain::configuration::{BaseAddress, InvalidValue};
    /// # use domain::discovery::DiscoveryFile;
    /// let base = BaseAddress::parse("https://example.com/")?;
    /// let request = RequestPath::parse("/robots.txt", &base).map_err(|_| InvalidValue::Empty)?;
    /// assert_eq!(DiscoveryFile::of(&request), Some(DiscoveryFile::Robots));
    /// # Ok::<(), InvalidValue>(())
    /// ```
    #[must_use]
    pub fn of(request: &RequestPath) -> Option<Self> {
        match request.segments() {
            [name] if !request.ends_in_slash() => Self::named(name),
            _ => None,
        }
    }

    /// The file called `name`.
    fn named(name: &str) -> Option<Self> {
        let former = |name: &str| {
            let part = name.strip_prefix("wp-sitemap-");
            name == FORMER || part.is_some_and(|part| part.strip_suffix(".xml").is_some())
        };
        match name {
            ROBOTS => Some(Self::Robots),
            ICON => Some(Self::Icon),
            name if former(name) => Some(Self::FormerSitemap),
            name => SitemapFile::named(name).map(Self::Sitemap),
        }
    }

    /// Its path below the base address, without a `/` before it.
    #[must_use]
    pub fn path(&self) -> String {
        match self {
            Self::Sitemap(file) => file.name(),
            Self::Robots => ROBOTS.to_owned(),
            Self::Icon => ICON.to_owned(),
            Self::FormerSitemap => FORMER.to_owned(),
        }
    }

    /// Whether crawlers and browsers look for it at the top of a host only, so that a site below a path
    /// does not have it.
    #[must_use]
    pub const fn is_of_host(&self) -> bool {
        matches!(self, Self::Robots | Self::Icon)
    }
}

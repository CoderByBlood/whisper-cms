//! What visitors get of a medium (specs/037-media-references research R6 to R9), and the sources of media that a
//! site has.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::form::{FilledForm, Unfit};
use super::provider::{LibrarySource, LibrarySources, MediaHosts, MediaProvider};
use super::{LibraryName, MediaReference, MediaType, MediumName, PictureSize, Sort};
use crate::configuration::{BaseAddress, Fingerprint};
use crate::content::LinkTarget;
use crate::policy::ExtensionId;

/// A form of a picture with another width.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Variant {
    /// Where visitors get it.
    pub address: String,
    /// Its width in pixels.
    pub width: u16,
}

/// A medium as visitors get it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shown {
    /// Where visitors get it.
    pub address: String,
    /// The width and height of a picture, as far as they are known.
    pub pixels: Option<PictureSize>,
    /// Its variants, the narrowest first, none of them wider than the picture if its width is known.
    pub variants: Vec<Variant>,
}

impl Shown {
    /// The attributes of an `<img>` with this picture that let a browser choose a variant and leave the right
    /// room for it: `srcset`, `width`, and `height`, as far as they are known. The picture itself is among the
    /// choices if its width is known. No `srcset` is given if one of the addresses could not stand in it, as one
    /// with a space.
    ///
    /// ```
    /// use domain::media::{PictureSize, Shown, Variant};
    ///
    /// let shown = Shown {
    ///     address: "/media/a.jpg".to_owned(),
    ///     pixels: PictureSize::new(800, 600),
    ///     variants: vec![Variant { address: "https://a.example/320/a".to_owned(), width: 320 }],
    /// };
    /// let srcset = "https://a.example/320/a 320w, /media/a.jpg 800w".to_owned();
    /// assert_eq!(
    ///     shown.attributes(),
    ///     [("srcset", srcset), ("width", "800".to_owned()), ("height", "600".to_owned())]
    /// );
    /// assert_eq!(Shown::default().attributes(), []);
    /// ```
    #[must_use]
    pub fn attributes(&self) -> Vec<(&'static str, String)> {
        let mut attributes = Vec::new();
        let addresses = { self.variants.iter() }.map(|variant| &variant.address);
        if !self.variants.is_empty() && addresses.chain([&self.address]).all(|one| fits(one)) {
            let own = self.pixels.map(|pixels| (&self.address, pixels.width()));
            let all = { self.variants.iter() }.map(|variant| (&variant.address, variant.width));
            let mut srcset = String::new();
            for (address, width) in all.chain(own) {
                let before = if srcset.is_empty() { "" } else { ", " };
                let _ = write!(srcset, "{before}{address} {width}w");
            }
            attributes.push(("srcset", srcset));
        }
        if let Some(pixels) = self.pixels {
            attributes.push(("width", pixels.width().to_string()));
            attributes.push(("height", pixels.height().to_string()));
        }
        attributes
    }

    /// Whether an author gave an `<img>` with the attributes `names` one of those of [`Self::attributes`], so
    /// that none is added.
    #[must_use]
    pub fn is_given<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
        names.any(|name| matches!(name, "srcset" | "width" | "height"))
    }
}

/// Whether `address` can stand in a `srcset`, where spaces and commas come between addresses.
fn fits(address: &str) -> bool {
    !address.is_empty()
        && !address.contains(|c: char| c.is_whitespace() || c.is_control())
        && !address.starts_with(',')
        && !address.ends_with(',')
}

/// What a site knows of a plugin that one of its sources names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaPlugin {
    /// It did not pass its check, or is not trusted, or lacks a grant that it needs.
    Refused,
    /// It is sound: with what it says of media, and the hosts that the site grants it.
    Sound(Option<Box<MediaProvider>>, MediaHosts),
}

/// Why no medium of a source can be shown.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotUsable {
    /// The plugin is not there.
    #[error("the plugin is not installed")]
    NotInstalled,
    /// The plugin is there and may not run.
    #[error("the plugin cannot be used")]
    Refused,
    /// The plugin says nothing of media.
    #[error("the plugin provides no media")]
    NoProvider,
    /// The site does not let the plugin provide media.
    #[error("the policy does not grant `serve-media`")]
    NotGranted,
    /// The site does not let media come from this host.
    #[error("the policy does not grant the host `{0}` in `media`")]
    HostNotGranted(String),
    /// The site does not say this.
    #[error("the value `{0}` is missing")]
    Lacks(String),
    /// The plugin does not ask for this.
    #[error("the plugin has no value `{0}`")]
    Undeclared(String),
    /// With the values of the site, this should be a host and is none.
    #[error("the values make `{0}`, which is no host")]
    NoHost(String),
    /// With the values of the site, a part of the path is `.` or `..`.
    #[error("the values make `.` or `..` a part of the address")]
    Dots,
}

impl From<Unfit> for NotUsable {
    fn from(unfit: Unfit) -> Self {
        match unfit {
            Unfit::Lacks(name) => Self::Lacks(name.to_string()),
            Unfit::Host(host) => Self::NoHost(host),
            Unfit::Dots => Self::Dots,
        }
    }
}

/// A source that can be used: the addresses of its plugin with all that the site decides filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    address: FilledForm,
    widths: Vec<u16>,
    variant: Option<FilledForm>,
    local: Option<FilledForm>,
    hosts: BTreeSet<String>,
}

impl Source {
    /// What `named` can do, whose plugin is `plugin`.
    fn of(named: &LibrarySource, plugin: Option<&MediaPlugin>) -> Result<Self, NotUsable> {
        let (provider, granted) = match plugin {
            None => return Err(NotUsable::NotInstalled),
            Some(MediaPlugin::Refused) => return Err(NotUsable::Refused),
            Some(MediaPlugin::Sound(None, _)) => return Err(NotUsable::NoProvider),
            Some(MediaPlugin::Sound(Some(provider), granted)) => (provider, granted),
        };
        if granted.is_empty() {
            return Err(NotUsable::NotGranted);
        }
        let mut given = named.values.keys();
        if let Some(name) = given.find(|name| !provider.values().has(name)) {
            return Err(NotUsable::Undeclared(name.to_string()));
        }
        let mut hosts = BTreeSet::new();
        let mut filled = |form: &super::AddressForm| {
            let (host, form) = form.with(&named.values)?;
            if granted.has(&host) {
                hosts.insert(host.as_str().to_owned());
                Ok(form)
            } else {
                Err(NotUsable::HostNotGranted(host.as_str().to_owned()))
            }
        };
        let address = filled(provider.address())?;
        let variant = provider.variant().map(&mut filled).transpose()?;
        let local = provider.local().map(&mut filled).transpose()?;
        Ok(Self {
            address,
            widths: provider.widths().to_vec(),
            variant,
            local,
            hosts,
        })
    }

    /// The variants by `form` of `medium`, a picture with `pixels`: those that are narrower, or all if its width is
    /// not known.
    fn variants(
        &self,
        form: Option<&FilledForm>,
        medium: &str,
        pixels: Option<PictureSize>,
    ) -> Vec<Variant> {
        let narrower = |width: &u16| pixels.is_none_or(|pixels| *width < pixels.width());
        let widths = self.widths.iter().copied().filter(narrower);
        let variants = form.map(|form| {
            let variant = |width| Variant {
                address: form.address(medium, width),
                width,
            };
            widths.map(variant).collect()
        });
        variants.unwrap_or_default()
    }
}

/// Whether variants of a file with this `name` are worth it: it can be a picture, and not one that is sharp in every
/// width or that moves.
fn has_variants(name: &str) -> bool {
    let still = |of: MediaType| !matches!(of.name(), "image/svg+xml" | "image/gif" | "image/apng");
    Sort::of(name) != Sort::Other && MediaType::of(name).is_none_or(still)
}

/// The sources of media that a site has, each with what it can do or why it cannot be used. No reference leads to
/// another host than those that the policy grants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Library {
    all: BTreeMap<LibraryName, (ExtensionId, Result<Source, NotUsable>)>,
    variants: Option<LibraryName>,
}

impl Library {
    /// That of a site without sources.
    pub const NONE: &'static Self = &Self {
        all: BTreeMap::new(),
        variants: None,
    };

    /// The sources that a site names, with its `plugins`, as far as sources name these.
    #[must_use]
    pub fn new(sources: &LibrarySources, plugins: &BTreeMap<ExtensionId, MediaPlugin>) -> Self {
        let all = sources.iter().map(|(name, named)| {
            let source = Source::of(named, plugins.get(&named.plugin));
            (name.clone(), (named.plugin.clone(), source))
        });
        Self {
            all: all.collect(),
            variants: sources.variants().cloned(),
        }
    }

    /// That of a site whose only source is `name`, as `source` says, with a plugin that has `provider` and is granted
    /// every host it needs. The source makes the variants of the site's own pictures too. A test of a plugin has this.
    ///
    /// # Errors
    ///
    /// Why the source cannot be used.
    pub fn granted(
        name: LibraryName,
        source: &LibrarySource,
        provider: &MediaProvider,
    ) -> Result<Self, NotUsable> {
        let forms = [
            Some(provider.address()),
            provider.variant(),
            provider.local(),
        ];
        let hosts = { forms.into_iter().flatten() }
            .map(|form| form.with(&source.values).map(|(host, _)| host))
            .collect::<Result<_, _>>()?;
        let plugin =
            MediaPlugin::Sound(Some(Box::new(provider.clone())), MediaHosts::all_of(hosts));
        let usable = Source::of(source, Some(&plugin))?;
        Ok(Self {
            all: BTreeMap::from([(name.clone(), (source.plugin.clone(), Ok(usable)))]),
            variants: Some(name),
        })
    }

    /// What visitors of a site at `base` get for `reference`, whose width and height are `pixels` as far as they are
    /// known; `None` for a medium of a source that is not there or cannot be used.
    #[must_use]
    pub fn shown(
        &self,
        reference: &MediaReference,
        pixels: Option<PictureSize>,
        base: &BaseAddress,
    ) -> Option<Shown> {
        match reference {
            MediaReference::Local(path) => {
                Some(self.local(LinkTarget::image_address(path, base), pixels, base))
            }
            MediaReference::Library(source, name) => self.medium(source, name, pixels),
            MediaReference::Address(address) => Some(Shown {
                address: address.clone(),
                pixels,
                variants: Vec::new(),
            }),
        }
    }

    /// The file of the site at `address`, which begins with the path of `base`, with the variants of it that the
    /// site has made by a service.
    #[must_use]
    pub fn local(&self, address: String, pixels: Option<PictureSize>, base: &BaseAddress) -> Shown {
        let source = self.variants.as_ref().and_then(|name| self.source(name));
        let source = source.filter(|_| has_variants(&address));
        let variants = source.map(|source| {
            let whole = base.origin() + &address;
            source.variants(source.local.as_ref(), &whole, pixels)
        });
        Shown {
            address,
            pixels,
            variants: variants.unwrap_or_default(),
        }
    }

    /// The medium `name` of `source`, if that is there and can be used.
    #[must_use]
    pub fn medium(
        &self,
        source: &LibraryName,
        name: &MediumName,
        pixels: Option<PictureSize>,
    ) -> Option<Shown> {
        let source = self.source(source)?;
        let name = name.as_str();
        let form = source.variant.as_ref().filter(|_| has_variants(name));
        Some(Shown {
            address: source.address.address(name, 0),
            pixels,
            variants: source.variants(form, name, pixels),
        })
    }

    /// The source `name`, if it can be used.
    fn source(&self, name: &LibraryName) -> Option<&Source> {
        self.all.get(name)?.1.as_ref().ok()
    }

    /// Whether the site names no source.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Whether the site names a source `name`, usable or not.
    #[must_use]
    pub fn has(&self, name: &LibraryName) -> bool {
        self.all.contains_key(name)
    }

    /// The source that makes the variants of the site's own pictures.
    #[must_use]
    pub const fn variants(&self) -> Option<&LibraryName> {
        self.variants.as_ref()
    }

    /// Every source with its plugin and the hosts that its media come from, or why it cannot be used; in the order of
    /// the names.
    pub fn sources(
        &self,
    ) -> impl Iterator<
        Item = (
            &LibraryName,
            &ExtensionId,
            Result<&BTreeSet<String>, &NotUsable>,
        ),
    > {
        self.all.iter().map(|(name, (plugin, source))| {
            (name, plugin, source.as_ref().map(|source| &source.hosts))
        })
    }

    /// The digest of all that decides an address: finished HTML is right only for the one it was made with
    /// (research R10). The address of the site's host is part of that when a service makes variants of the site's own
    /// pictures, as it is told where they are; the path of `base` is not in it.
    #[must_use]
    pub fn digest(&self, base: &BaseAddress) -> Fingerprint {
        let all = self.all.iter().map(|(name, (_, source))| {
            let source = source.as_ref().ok();
            let forms = source.map(|one| (&one.address, &one.widths, &one.variant, &one.local));
            (name.to_string(), format!("{forms:?}"))
        });
        let variants = self
            .variants
            .iter()
            .map(|name| (format!("variants of {}", base.origin()), name.to_string()));
        Fingerprint::of_lines(b"whispercms-library\n", all.chain(variants))
    }
}

//! Plugins that provide media, and the sources that a site names (specs/037-media-references research R6, R7).

use std::collections::{BTreeMap, BTreeSet};

use super::form::{AddressForm, AddressOf, AddressProblem, SourceValue};
use super::reference::LibraryName;
use crate::configuration::InvalidValue;
use crate::extension::ShownText;
use crate::extension::starter::quoted;
use crate::policy::ExtensionId;
use crate::serving_way::HostName;
use crate::setting::SettingName;

/// The widths that a provider has variants in: 1–10 numbers of pixels from 16 to 8,192, rising.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Widths(Vec<u16>);

impl Widths {
    /// The most widths.
    pub const MAX: usize = 10;

    /// The narrowest variant.
    pub const NARROWEST: u16 = 16;

    /// The widest variant.
    pub const WIDEST: u16 = 8192;

    /// Checks widths.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`], [`InvalidValue::TooMany`], or [`InvalidValue::Malformed`].
    pub fn new(widths: &[i64]) -> Result<Self, InvalidValue> {
        let checked = widths.iter().map(|width| u16::try_from(*width).ok());
        let checked: Option<Vec<_>> = checked
            .map(|width| width.filter(|width| (Self::NARROWEST..=Self::WIDEST).contains(width)))
            .collect();
        match checked {
            _ if widths.is_empty() => Err(InvalidValue::TooFew { min: 1 }),
            _ if widths.len() > Self::MAX => Err(InvalidValue::TooMany { max: Self::MAX }),
            Some(checked) if checked.is_sorted_by(|one, next| one < next) => Ok(Self(checked)),
            _ => Err(InvalidValue::Malformed {
                reason: "must be whole numbers of pixels from 16 to 8192, each greater than the one before",
            }),
        }
    }

    /// The widths, the narrowest first.
    #[must_use]
    pub fn all(&self) -> &[u16] {
        &self.0
    }
}

/// What a provider asks a site for, such as the name of its account: at most [`Self::MAX`] values, each with what
/// it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderValues(BTreeMap<SettingName, ShownText>);

impl ProviderValues {
    /// The most values.
    pub const MAX: usize = 10;

    /// Checks values.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`], and [`InvalidValue::Malformed`] for one with the name of a place that addresses
    /// have anyway.
    pub fn new(values: BTreeMap<SettingName, ShownText>) -> Result<Self, InvalidValue> {
        let taken = |name: &SettingName| matches!(name.as_str(), "name" | "width" | "address");
        if values.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else if values.keys().any(taken) {
            Err(InvalidValue::Malformed {
                reason: "`name`, `width`, and `address` have a meaning of their own in addresses",
            })
        } else {
            Ok(Self(values))
        }
    }

    /// Every value with what it is, in the order of the names.
    pub fn iter(&self) -> impl Iterator<Item = (&SettingName, &ShownText)> {
        self.0.iter()
    }

    /// Whether `name` is one of them.
    #[must_use]
    pub fn has(&self, name: &SettingName) -> bool {
        self.0.contains_key(name)
    }
}

/// The variants of pictures that a provider makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variants {
    widths: Widths,
    address: AddressForm,
    local: Option<AddressForm>,
}

/// What a manifest says of variants: the address of one, and that of one of a picture of the site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenVariants<'a> {
    /// The widths.
    pub widths: Widths,
    /// The address of a variant.
    pub address: &'a str,
    /// The address of a variant of a picture of the site, if the provider makes these.
    pub local: Option<&'a str>,
}

/// How a plugin makes the addresses of media with a service. It is data, and no code of the plugin runs for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaProvider {
    description: ShownText,
    values: ProviderValues,
    address: AddressForm,
    variants: Option<Variants>,
}

impl MediaProvider {
    /// A provider that asks for `values`, with the `address` of its media and perhaps `variants`.
    ///
    /// # Errors
    ///
    /// The first problem of each address.
    pub fn new(
        description: ShownText,
        values: ProviderValues,
        address: &str,
        variants: Option<WrittenVariants<'_>>,
    ) -> Result<Self, Vec<(AddressOf, AddressProblem)>> {
        let names: Vec<_> = values.0.keys().cloned().collect();
        let mut problems = Vec::new();
        let mut read = |text: &str, of| {
            let read = AddressForm::parse(text, of, &names);
            read.map_err(|problem| problems.push((of, problem))).ok()
        };
        let address = read(address, AddressOf::Medium);
        let variants = variants.map(|written| {
            let address = read(written.address, AddressOf::Variant);
            let local = written.local.map(|local| read(local, AddressOf::Local));
            address
                .zip(Some(local.flatten()))
                .map(|(address, local)| Variants {
                    widths: written.widths,
                    address,
                    local,
                })
        });
        match address {
            Some(address) if problems.is_empty() => Ok(Self {
                description,
                values,
                address,
                variants: variants.flatten(),
            }),
            _ => Err(problems),
        }
    }

    /// What it is, for the owner of a site.
    #[must_use]
    pub const fn description(&self) -> &ShownText {
        &self.description
    }

    /// What it asks a site for.
    #[must_use]
    pub const fn values(&self) -> &ProviderValues {
        &self.values
    }

    /// The address of a medium.
    #[must_use]
    pub const fn address(&self) -> &AddressForm {
        &self.address
    }

    /// The widths that it has variants in; empty without variants.
    #[must_use]
    pub fn widths(&self) -> &[u16] {
        self.variants
            .as_ref()
            .map_or(&[], |variants| variants.widths.all())
    }

    /// The address of a variant, if it makes any.
    #[must_use]
    pub fn variant(&self) -> Option<&AddressForm> {
        self.variants.as_ref().map(|variants| &variants.address)
    }

    /// The address of a variant of a picture of the site, if it makes these.
    #[must_use]
    pub fn local(&self) -> Option<&AddressForm> {
        self.variants
            .as_ref()
            .and_then(|variants| variants.local.as_ref())
    }

    /// The hosts that its addresses have, as they were written, each once and in order.
    #[must_use]
    pub fn hosts(&self) -> BTreeSet<&str> {
        let addresses = [Some(&self.address), self.variant(), self.local()];
        addresses
            .into_iter()
            .flatten()
            .map(AddressForm::host)
            .collect()
    }

    /// The tables of the declaration, in the TOML of a manifest. Reading them gives the same provider.
    #[must_use]
    pub fn to_toml(&self) -> String {
        let description = quoted(self.description.as_str());
        let address = quoted(self.address.as_str());
        let media = format!("\n[media]\ndescription = {description}\naddress = {address}\n");
        let variants = self.variants.as_ref().map(|variants| {
            let widths: Vec<_> = variants.widths.0.iter().map(u16::to_string).collect();
            let address = quoted(variants.address.as_str());
            let widths = widths.join(", ");
            format!("\n[media.variants]\nwidths = [{widths}]\naddress = {address}\n")
        });
        let local = { self.local() }
            .map(|local| format!("\n[media.local]\naddress = {}\n", quoted(local.as_str())));
        let values = self.values.iter().map(|(name, about)| {
            let about = quoted(about.as_str());
            format!("\n[media.values.{name}]\ndescription = {about}\n")
        });
        let tables = variants.into_iter().chain(local).chain(values);
        std::iter::once(media).chain(tables).collect()
    }
}

/// The hosts that a site lets a plugin show media from: at most [`Self::MAX`] names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaHosts(BTreeSet<HostName>);

impl MediaHosts {
    /// The most hosts.
    pub const MAX: usize = 20;

    /// Checks hosts.
    ///
    /// # Errors
    ///
    /// The position of the first host that has a problem, and the problem: [`InvalidValue::TooMany`],
    /// [`InvalidValue::Duplicate`], or one of [`HostName::parse`].
    pub fn new(hosts: &[impl AsRef<str>]) -> Result<Self, (usize, InvalidValue)> {
        if hosts.len() > Self::MAX {
            return Err((Self::MAX, InvalidValue::TooMany { max: Self::MAX }));
        }
        let mut all = BTreeSet::new();
        for (position, host) in hosts.iter().enumerate() {
            let host = HostName::parse(host.as_ref()).map_err(|error| (position, error))?;
            if !all.insert(host) {
                return Err((position, InvalidValue::Duplicate));
            }
        }
        Ok(Self(all))
    }

    /// Exactly `hosts`.
    pub(super) const fn all_of(hosts: BTreeSet<HostName>) -> Self {
        Self(hosts)
    }

    /// The hosts, in order.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(HostName::as_str)
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether `host` is one of them.
    pub(super) fn has(&self, host: &HostName) -> bool {
        self.0.contains(host)
    }
}

/// A place outside the site that a site gave a name, where its media are kept.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LibrarySource {
    /// The plugin that makes the addresses.
    pub plugin: ExtensionId,
    /// What the plugin asks for.
    pub values: BTreeMap<SettingName, SourceValue>,
}

/// The sources of media that a site names: at most [`Self::MAX`]; and the one that makes the variants of the site's
/// own pictures.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LibrarySources {
    all: BTreeMap<LibraryName, LibrarySource>,
    variants: Option<LibraryName>,
}

impl LibrarySources {
    /// The most sources.
    pub const MAX: usize = 32;

    /// The sources `all`, of which `variants` makes the variants of the site's own pictures.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`], and [`InvalidValue::Malformed`] if `variants` is none of them.
    pub fn new(
        all: BTreeMap<LibraryName, LibrarySource>,
        variants: Option<LibraryName>,
    ) -> Result<Self, InvalidValue> {
        if all.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else if variants
            .as_ref()
            .is_some_and(|name| !all.contains_key(name))
        {
            Err(InvalidValue::Malformed {
                reason: "must be the name of a source, as in `[library.photos]`",
            })
        } else {
            Ok(Self { all, variants })
        }
    }

    /// Every source with its name, in the order of the names.
    pub fn iter(&self) -> impl Iterator<Item = (&LibraryName, &LibrarySource)> {
        self.all.iter()
    }

    /// The lines of a fingerprint for them; none without a source.
    pub(crate) fn lines(&self) -> impl Iterator<Item = (String, String)> {
        let all = self.all.iter().flat_map(|(name, source)| {
            let plugin = (format!("library.{name}.plugin"), source.plugin.to_string());
            let values = source.values.iter().map(move |(value, given)| {
                let given = given.as_str().to_owned();
                (format!("library.{name}.values.{value}"), given)
            });
            std::iter::once(plugin).chain(values)
        });
        let variants = self.variants.iter();
        all.chain(variants.map(|name| ("media.variants".to_owned(), name.to_string())))
    }

    /// The source that makes the variants of the site's own pictures.
    #[must_use]
    pub const fn variants(&self) -> Option<&LibraryName> {
        self.variants.as_ref()
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
}

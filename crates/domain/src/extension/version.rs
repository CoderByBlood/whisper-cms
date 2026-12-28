//! The versions of extensions and of what WhisperCMS offers them (research R16).

use std::fmt;

use semver::{Comparator, Op, Prerelease, Version, VersionReq};

use crate::configuration::InvalidValue;

/// The most bytes of a version or a range.
const MAX: usize = 128;

/// Refuses a text that is too long to be read.
fn bounded(text: &str) -> Result<&str, InvalidValue> {
    if text.len() > MAX {
        Err(InvalidValue::TooLong {
            max: MAX,
            found: text.len(),
        })
    } else {
        Ok(text)
    }
}

/// The version of an extension: a semantic version, such as `1.2.0`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtensionVersion(Version);

impl ExtensionVersion {
    /// `0.0.0`, which stands in until a value is known.
    pub(super) const UNSET: Self = Self(Version::new(0, 0, 0));

    /// Reads a version.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] for more than 128 bytes, and [`InvalidValue::Malformed`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        bounded(text).and_then(|text| {
            Version::parse(text)
                .map(Self)
                .or(Err(InvalidValue::Malformed {
                    reason: "must be a semantic version, such as `1.2.0`",
                }))
        })
    }
}

impl fmt::Display for ExtensionVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Everything that WhisperCMS offers to extensions, which has a version of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostInterface(Version);

impl HostInterface {
    /// What this version of WhisperCMS offers: 0.3.16, which is the log, the start, events,
    /// what themes answer routes with, what plugins propose, events of plugins, endpoints,
    /// calls to services, settings, searches, feeds, the template hierarchy, child themes, menus,
    /// widgets, components, media, content for plugins and sitemaps, and changes of content.
    pub const CURRENT: Self = Self::new(0, 3, 16);

    /// The host interface with the version `major.minor.patch`.
    #[must_use]
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self(Version::new(major, minor, patch))
    }
}

impl fmt::Display for HostInterface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Which of the two has to be updated so that an extension can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Incompatible {
    /// The extension requires a host interface that comes after this one.
    WhisperTooOld,
    /// The extension was made for a host interface before this one.
    ExtensionTooOld,
}

/// A range of semantic versions, written as in Cargo: `^0.1`, or `>=1.2, <1.5`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VersionRange(VersionReq);

impl VersionRange {
    /// Reads a range.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooLong`] for more than 128 bytes, and [`InvalidValue::Malformed`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        bounded(text).and_then(|text| {
            VersionReq::parse(text)
                .map(Self)
                .or(Err(InvalidValue::Malformed {
                    reason: "must be a range of semantic versions, such as `^0.1` or \
                             `>=1.2, <1.5`",
                }))
        })
    }

    /// The range of `version` and what is compatible with it, as in Cargo.
    ///
    /// ```
    /// use domain::extension::{ExtensionVersion, VersionRange};
    ///
    /// let version = ExtensionVersion::parse("0.1.4")?;
    /// let range = VersionRange::since(&version);
    /// assert_eq!(range.to_string(), "^0.1.4");
    /// assert!(range.has(&version));
    /// assert!(!range.has(&ExtensionVersion::parse("0.2.0")?));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    #[must_use]
    pub fn since(version: &ExtensionVersion) -> Self {
        let Version {
            major,
            minor,
            patch,
            pre,
            ..
        } = version.0.clone();
        let since = Comparator {
            op: Op::Caret,
            major,
            minor: Some(minor),
            patch: Some(patch),
            pre,
        };
        Self(VersionReq {
            comparators: vec![since],
        })
    }

    /// Whether `version` is in this range.
    #[must_use]
    pub fn has(&self, version: &ExtensionVersion) -> bool {
        self.0.matches(&version.0)
    }
}

impl fmt::Display for VersionRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The versions of the host interface that an extension works with.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HostRequirement(VersionRange);

impl HostRequirement {
    /// Every version, which stands in until the range is known.
    pub(super) const ANY: Self = Self(VersionRange(VersionReq::STAR));

    /// Reads a range.
    ///
    /// # Errors
    ///
    /// As [`VersionRange::parse`].
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        VersionRange::parse(text).map(Self)
    }

    /// This range for an extension that needs proposals, which came with 0.3.2
    /// (specs/026-plugin-response-proposals research R14): `^0.3.2` if versions without them are in it.
    #[must_use]
    pub(super) fn with_proposals(&self) -> Self {
        self.since(2)
    }

    /// This range for a plugin that emits events or listens to other plugins, which came with 0.3.3
    /// (specs/081-plugin-events research R13): `^0.3.3` if versions without them are in it.
    #[must_use]
    pub(super) fn with_plugin_events(&self) -> Self {
        self.since(3)
    }

    /// This range for a plugin with endpoints, which came with 0.3.4 (specs/027-plugin-endpoints
    /// research R13): `^0.3.4` if versions without them are in it.
    #[must_use]
    pub(super) fn with_endpoints(&self) -> Self {
        self.since(4)
    }

    /// This range for a plugin that calls services, which came with 0.3.5 (specs/028-outbound-network):
    /// `^0.3.5` if versions without them are in it.
    #[must_use]
    pub(super) fn with_services(&self) -> Self {
        self.since(5)
    }

    /// This range for an extension with settings, which came with 0.3.6
    /// (specs/029-extension-configuration): `^0.3.6` if versions without them are in it.
    #[must_use]
    pub(super) fn with_settings(&self) -> Self {
        self.since(6)
    }

    /// This range for a theme with a route for searches, which came with 0.3.7
    /// (specs/030-site-search): `^0.3.7` if versions without them are in it.
    #[must_use]
    pub(super) fn with_searches(&self) -> Self {
        self.since(7)
    }

    /// This range for a theme with a route for feeds, or that says what it accepts for them, which
    /// came with 0.3.8 (specs/031-feeds): `^0.3.8` if versions without them are in it.
    #[must_use]
    pub fn with_feeds(&self) -> Self {
        self.since(8)
    }

    /// This range for a theme that says something about its templates, which came with 0.3.9
    /// (specs/032-default-theme): `^0.3.9` if versions without them are in it.
    #[must_use]
    pub fn with_templates(&self) -> Self {
        self.since(9)
    }

    /// This range for a theme with a parent, which came with 0.3.10 (specs/033-child-themes): `^0.3.10` if
    /// versions without them are in it.
    #[must_use]
    pub fn with_parent(&self) -> Self {
        self.since(10)
    }

    /// This range for a theme that declares locations for menus, or says whether it accepts entries of
    /// plugins, which came with 0.3.11 (specs/034-navigation-menus): `^0.3.11` if versions without them
    /// are in it.
    #[must_use]
    pub fn with_menus(&self) -> Self {
        self.since(11)
    }

    /// This range for a theme that declares regions, or says whether it accepts widgets of plugins, and
    /// for a plugin with widgets, which came with 0.3.12 (specs/035-theme-regions-widgets): `^0.3.12` if
    /// versions without them are in it.
    #[must_use]
    pub fn with_widgets(&self) -> Self {
        self.since(12)
    }

    /// This range for a plugin with components, which came with 0.3.13 (specs/036-content-components):
    /// `^0.3.13` if versions without them are in it.
    #[must_use]
    pub fn with_components(&self) -> Self {
        self.since(13)
    }

    /// This range for a plugin that provides media, which came with 0.3.14 (specs/037-media-references):
    /// `^0.3.14` if versions without them are in it.
    #[must_use]
    pub fn with_media(&self) -> Self {
        self.since(14)
    }

    /// This range for a plugin that reads published content, and for an extension that guides crawlers, which came
    /// with 0.3.15 (specs/038-sitemaps-discovery): `^0.3.15` if versions without them are in it.
    #[must_use]
    pub fn with_discovery(&self) -> Self {
        self.since(15)
    }

    /// This range for a plugin that hears of changed content, which came with 0.3.16
    /// (specs/039-live-content-updates): `^0.3.16` if versions without them are in it.
    #[must_use]
    pub fn with_changes(&self) -> Self {
        self.since(16)
    }

    /// This range, or `^0.3.<patch>` if 0.3 versions before that are in it.
    fn since(&self, patch: u64) -> Self {
        let before = (0..patch).any(|one| self.check(&HostInterface::new(0, 3, one)).is_ok());
        if !before {
            return self.clone();
        }
        let since = Comparator {
            op: Op::Caret,
            major: 0,
            minor: Some(3),
            patch: Some(patch),
            pre: Prerelease::EMPTY,
        };
        Self(VersionRange(VersionReq {
            comparators: vec![since],
        }))
    }

    /// Whether `host` is in this range.
    ///
    /// ```
    /// use domain::extension::{HostInterface, HostRequirement, Incompatible};
    ///
    /// let host = HostInterface::new(1, 4, 0);
    /// assert_eq!(HostRequirement::parse("^1.2")?.check(&host), Ok(()));
    /// assert_eq!(HostRequirement::parse("^2")?.check(&host), Err(Incompatible::WhisperTooOld));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Incompatible`]: when any part of the range asks for a later version, it is WhisperCMS that
    /// is too old, otherwise the extension.
    pub fn check(&self, host: &HostInterface) -> Result<(), Incompatible> {
        let range = &self.0.0;
        if range.matches(&host.0) {
            Ok(())
        } else if range
            .comparators
            .iter()
            .any(|part| !part.matches(&host.0) && asks_for_later(part, &host.0))
        {
            Err(Incompatible::WhisperTooOld)
        } else {
            Err(Incompatible::ExtensionTooOld)
        }
    }
}

impl fmt::Display for HostRequirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Whether `part`, which `host` does not fulfil, would be fulfilled by a later version.
fn asks_for_later(part: &Comparator, host: &Version) -> bool {
    match part.op {
        Op::Greater | Op::GreaterEq => true,
        Op::Less | Op::LessEq => false,
        // Any other names a version, and what is compatible with it lies at or after it.
        _ => {
            let named = (part.major, part.minor.unwrap_or(0), part.patch.unwrap_or(0));
            named > (host.major, host.minor, host.patch)
        }
    }
}

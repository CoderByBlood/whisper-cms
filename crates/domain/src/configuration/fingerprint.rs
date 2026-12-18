//! The configuration fingerprint (data-model.md "Fingerprint encoding"; research R6).

use std::fmt::{self, Write as _};

use sha2::{Digest, Sha256};

use super::SiteConfiguration;

/// Identifies a site configuration's values, whatever their formatting: comments, whitespace, key
/// order, and equivalent spellings never change it, and any changed value does. Displayed as
/// `sha256:` and 64 lowercase hexadecimal digits. Stable for a given release.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    /// The SHA-256 digest.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = self
            .0
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}");
                hex
            });
        write!(f, "sha256:{hex}")
    }
}

impl SiteConfiguration {
    /// The fingerprint of this configuration.
    ///
    /// ```
    /// # use std::collections::BTreeMap;
    /// # use domain::configuration::*;
    /// # fn main() -> Result<(), InvalidValue> {
    /// let site = SiteConfiguration::new(
    ///     SiteTitle::new("Example")?,
    ///     None,
    ///     BaseAddress::parse("https://example.com")?,
    ///     TimeZoneName::utc(),
    ///     Environments::new(BTreeMap::from([(
    ///         EnvironmentName::new("production")?,
    ///         BranchName::new("main")?,
    ///     )]))?,
    /// );
    /// assert!(site.fingerprint().to_string().starts_with("sha256:"));
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        let schema = self.schema().to_string();
        let fields = [
            ("schema", Some(schema.as_str())),
            ("site.title", Some(self.title().as_str())),
            (
                "site.description",
                self.description().map(super::SiteDescription::as_str),
            ),
            ("site.base_address", Some(self.base_address().as_str())),
            ("site.time_zone", Some(self.time_zone().as_str())),
        ];
        let environments = self
            .environments()
            .iter()
            .map(|(name, branch)| (format!("environments.{name}"), Some(branch.as_str())));
        // Taxonomy lines are written only when present, so a site that declares none keeps the
        // fingerprint it had before taxonomies existed (specs/012-taxonomies data-model.md).
        let taxonomies = self.taxonomies();
        let default_category = taxonomies.default_category().map(|path| {
            (
                "site.default_category".to_owned(),
                Some(path.as_str().to_owned()),
            )
        });
        let declared = taxonomies.declared().flat_map(|taxonomy| {
            let key = |field: &str| format!("taxonomies.{}.{field}", taxonomy.slug());
            let kinds: Vec<&str> = taxonomy.kinds().iter().map(|kind| kind.folder()).collect();
            [
                (key("name"), Some(taxonomy.name().as_str().to_owned())),
                (
                    key("hierarchical"),
                    Some(taxonomy.hierarchical().to_string()),
                ),
                (key("kinds"), Some(kinds.join(","))),
            ]
        });
        let owned: Vec<(String, Option<String>)> =
            default_category.into_iter().chain(declared).collect();
        let lines = fields
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .chain(environments)
            .chain(
                owned
                    .iter()
                    .map(|(key, value)| (key.clone(), value.as_deref())),
            );
        let digest = lines.fold(
            Sha256::new_with_prefix(b"whispercms-site-configuration\n"),
            |mut hasher, (key, value)| {
                hasher.update(line(&key, value));
                hasher
            },
        );
        Fingerprint(digest.finalize().into())
    }
}

/// One line of the encoding: `key:<len>:<value>\n`, or `key:-\n` when absent.
fn line(key: &str, value: Option<&str>) -> String {
    value.map_or_else(
        || format!("{key}:-\n"),
        |value| format!("{key}:{}:{value}\n", value.len()),
    )
}

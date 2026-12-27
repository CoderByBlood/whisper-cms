//! The policy fingerprint (research R9).

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};

use sha2::{Digest, Sha256};

use super::{ExtensionSelector, PathPattern, PolicySet, SignerRule};

/// Identifies a policy set's meaning: comments, formatting, and the order of files, roles,
/// grants, and identities never change it, and any changed rule does (FR-018). Displayed as
/// `sha256:` and 64 lowercase hexadecimal digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolicyFingerprint([u8; 32]);

impl PolicyFingerprint {
    /// The SHA-256 digest.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for PolicyFingerprint {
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

impl PolicySet {
    /// The fingerprint of this set together with `cedar`, the canonical forms of the policies of
    /// the owner's Cedar files in any order (each is one string, such as Cedar's JSON form).
    #[must_use]
    pub fn fingerprint(&self, cedar: &[String]) -> PolicyFingerprint {
        let mut lines = Vec::new();
        for role in self.roles() {
            let name = role.name();
            lines.push(line("role", name.as_str()));
            lines.push(line("source", role.source()));
            lines.push(line(
                "description",
                role.description().map_or("-", |d| d.as_str()),
            ));
            lines.extend(role.includes().iter().map(|r| line("includes", r.as_str())));
            lines.extend(role.grants().map(|g| line("grant", role.rule(g).as_str())));
        }
        for admin in self.admins() {
            lines.push(line("admin", admin.name().as_str()));
            lines.push(line("display", admin.display().as_str()));
            lines.push(line(
                "disabled",
                if admin.disabled() { "yes" } else { "no" },
            ));
            lines.extend(admin.roles().iter().map(|r| line("holds", r.as_str())));
            let keys: BTreeSet<&str> = admin
                .keys()
                .iter()
                .map(|k| k.fingerprint().as_str())
                .collect();
            lines.extend(keys.into_iter().map(|key| line("key", key)));
        }
        for (system, roles) in self.systems() {
            lines.push(line("system", system.as_str()));
            lines.extend(roles.iter().map(|r| line("holds", r.as_str())));
        }
        for (selector, roles) in self.extensions() {
            let name = match selector {
                ExtensionSelector::All => "*".to_owned(),
                ExtensionSelector::One(id) => id.to_string(),
            };
            lines.push(line("extension", &name));
            lines.extend(roles.iter().map(|r| line("holds", r.as_str())));
        }
        let signers: BTreeSet<String> = self.signer_rules().iter().map(signer_rule).collect();
        lines.extend(signers);
        for publisher in self.publishers() {
            lines.push(line("publisher", publisher.name().as_str()));
            let keys: BTreeSet<&str> = publisher
                .keys()
                .iter()
                .map(|key| key.fingerprint().as_str())
                .collect();
            lines.extend(keys.into_iter().map(|key| line("key", key)));
        }
        for grants in self.grants() {
            lines.push(line("grants", &grants.extension().to_string()));
            let capabilities = grants.capabilities().iter();
            lines.extend(capabilities.map(|one| line("capability", one.as_str())));
            lines.extend(grants.scripts().iter().map(|one| line("script", one)));
            let services = grants.services().iter();
            lines.extend(services.map(|one| line("service", &one.to_string())));
            lines.extend(grants.media().iter().map(|one| line("media", one)));
        }
        let mut cedar: Vec<&String> = cedar.iter().collect();
        cedar.sort();
        lines.extend(cedar.into_iter().map(|policy| line("cedar", policy)));
        let digest = lines.iter().fold(
            Sha256::new_with_prefix(b"whispercms-policy\n"),
            |mut hasher, line| {
                hasher.update(line);
                hasher
            },
        );
        PolicyFingerprint(digest.finalize().into())
    }
}

/// The lines of a signer rule. Its index is left out, because moving a rule within its file does
/// not change who may sign what.
fn signer_rule(rule: &SignerRule) -> String {
    let paths: BTreeSet<&str> = rule.paths().iter().map(PathPattern::as_str).collect();
    std::iter::once(line("signers", rule.source()))
        .chain(paths.into_iter().map(|path| line("path", path)))
        .chain(rule.roles().iter().map(|r| line("role", r.as_str())))
        .chain(rule.admins().iter().map(|a| line("admin", a.as_str())))
        .collect()
}

/// One line of the encoding: `key:<len>:<value>\n`.
fn line(key: &str, value: &str) -> String {
    format!("{key}:{}:{value}\n", value.len())
}

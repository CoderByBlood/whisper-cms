//! What a site's policy and its extensions say about each other
//! (specs/021-extension-sandbox-host research R7; FR-013, FR-024, FR-025).

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use domain::extension::{Access, Capability, EXTENSIONS_DIRECTORY, Need, PackagePath, Requests};
use domain::policy::{ExtensionId, PolicySet};

use super::InstalledExtensions;
use super::contents::at;
use crate::configuration::{Problem, ProblemCode};
use crate::policy::{GRANTS_FILE, GRANTS_KIND, POLICY_DIRECTORY};

/// What a [`Notice`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeCode {
    /// A grant of a capability that the extension does not request.
    NeedlessGrant,
    /// Grants for an extension that is not installed.
    GrantWithoutExtension,
    /// An extension that does without a capability that it requests.
    OptionalNotGranted,
    /// Themes are installed, and the site names none.
    ThemeNotChosen,
}

impl NoticeCode {
    /// Every kind of notice.
    pub const ALL: [Self; 4] = [
        Self::NeedlessGrant,
        Self::GrantWithoutExtension,
        Self::OptionalNotGranted,
        Self::ThemeNotChosen,
    ];

    /// The stable name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NeedlessGrant => "needless-grant",
            Self::GrantWithoutExtension => "grant-without-extension",
            Self::OptionalNotGranted => "optional-not-granted",
            Self::ThemeNotChosen => "theme-not-chosen",
        }
    }
}

impl fmt::Display for NoticeCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Something that an administrator may want to know. Unlike a [`Problem`], nothing is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// What it is about.
    pub code: NoticeCode,
    /// The file or folder that it is about.
    pub file: PathBuf,
    /// What there is to know, in one sentence.
    pub message: String,
    /// What can be done.
    pub help: String,
}

/// Compares the grants of `policy` with the packages `installed` below `top`, the site's folder
/// `extensions`. The problems are required requests that are not granted, for which a server would
/// not load the extension.
#[must_use]
pub fn review_grants(
    installed: &InstalledExtensions,
    top: &Path,
    policy: &PolicySet,
) -> (Vec<Problem>, Vec<Notice>) {
    let mut problems = Vec::new();
    let mut notices = Vec::new();
    for package in &installed.loaded {
        let manifest = package.manifest();
        let id = manifest.id();
        let requests = &manifest.capabilities;
        let file = at(
            &top.join(id.publisher().as_str()).join(id.name().as_str()),
            PackagePath::MANIFEST,
        );
        let grants = policy.granted(id);
        match Access::decide(requests, &grants) {
            Ok(access) => notices.extend(access.denied().iter().map(|capability| Notice {
                code: NoticeCode::OptionalNotGranted,
                file: file.clone(),
                message: format!(
                    "the extension `{id}` can use the capability `{capability}`, to {}, and runs \
                     without it",
                    capability.allows()
                ),
                help: grant_help(policy, id, requests),
            })),
            Err(missing) => problems.extend(not_granted(&file, policy, id, requests, &missing)),
        }
        let needless = grants.iter().filter(|one| !requests.contains_key(one));
        notices.extend(needless.map(|capability| Notice {
            code: NoticeCode::NeedlessGrant,
            file: file.clone(),
            message: format!(
                "the policy grants `{id}` the capability `{capability}`, which the extension does \
                 not request"
            ),
            help: format!(
                "delete it from `[grants.\"{id}\"]` in the policy, so that a later version of the \
                 extension does not have it unnoticed"
            ),
        }));
    }
    let there = |id: &ExtensionId| {
        let place = format!("{EXTENSIONS_DIRECTORY}/{id}");
        installed.loaded.iter().any(|one| one.manifest().id() == id)
            || installed.refused.iter().any(|one| one.place == place)
    };
    let without = policy.grants().filter(|one| !there(one.extension()));
    notices.extend(without.map(|one| Notice {
        code: NoticeCode::GrantWithoutExtension,
        file: top.to_owned(),
        message: format!(
            "the policy grants capabilities to `{}`, which is not installed",
            one.extension()
        ),
        help: format!(
            "delete `[grants.\"{}\"]` from the policy, or install the extension",
            one.extension()
        ),
    }));
    (problems, notices)
}

/// The problems that the extension `id`, whose manifest `file` has `requests`, requires `missing`,
/// which `policy` does not grant.
pub(super) fn not_granted(
    file: &Path,
    policy: &PolicySet,
    id: &ExtensionId,
    requests: &Requests,
    missing: &BTreeSet<Capability>,
) -> Vec<Problem> {
    let problem = |capability: &Capability| {
        Problem::new(
            ProblemCode::CapabilityNotGranted,
            file,
            format!(
                "the extension requires the capability `{capability}`, to {}, and the policy of \
                 this site does not grant it",
                capability.allows()
            ),
        )
        .setting(format!("capabilities.{capability}"))
        .help(Some(grant_help(policy, id, requests)))
    };
    missing.iter().map(problem).collect()
}

/// How to grant everything in `requests` to `id`.
fn grant_help(policy: &PolicySet, id: &ExtensionId, requests: &Requests) -> String {
    let advice = grant_advice(policy, id, requests);
    advice.map_or_default(|advice| format!("if you want to allow this, {advice}"))
}

/// What an administrator does to grant an extension everything that it requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantAdvice {
    /// What to do with the lines: the end of the sentence "to grant them, …".
    pub action: String,
    /// The lines for the policy: the whole entry of the extension.
    pub lines: String,
}

impl fmt::Display for GrantAdvice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:\n\n{}", self.action, self.lines)
    }
}

/// How to grant `id` everything in `requests`. `None` when `policy` grants all of it.
#[must_use]
pub fn grant_advice(
    policy: &PolicySet,
    id: &ExtensionId,
    requests: &Requests,
) -> Option<GrantAdvice> {
    let grants = policy.granted(id);
    if requests.keys().all(|one| grants.contains(one)) {
        return None;
    }
    // While there is one capability, an extension that lacks one has no entry yet that this would
    // have to replace.
    let action = format!("add this to {POLICY_DIRECTORY}/{GRANTS_FILE} and commit it");
    // A file of grants has at least one, so without any there is no such file.
    let head = if policy.grants().next().is_none() {
        format!("schema = 1\nkind = \"{GRANTS_KIND}\"\n\n")
    } else {
        String::new()
    };
    let names: Vec<_> = requests.keys().map(|one| format!("\"{one}\"")).collect();
    let optional: Vec<_> = requests
        .iter()
        .filter(|(_, need)| **need == Need::Optional)
        .map(|(one, _)| format!("# `{one}` is optional: the extension also runs without it.\n"))
        .collect();
    let optional = optional.concat();
    let lines = format!(
        "{head}{optional}[grants.\"{id}\"]\ncapabilities = [{}]",
        names.join(", ")
    );
    Some(GrantAdvice { action, lines })
}

//! What a site's policy and its extensions say about each other
//! (specs/021-extension-sandbox-host research R7; FR-013, FR-024, FR-025).

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use domain::extension::{Access, Capability, EXTENSIONS_DIRECTORY, Manifest, Need, PackagePath};
use domain::policy::{ExtensionId, PolicySet};
use domain::proposal::ScriptSources;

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
    /// A plugin may propose what the site's theme never accepts.
    NeverAccepted,
    /// A plugin that is not loaded, as an event of another that it requires does not fit. Only an
    /// install tells of this as a notice.
    EventsNotMatched,
    /// A plugin that runs without an event of another that does not fit.
    EventsLeftOut,
    /// A plugin listens to events of another that the site does not let emit any.
    NeverEmitted,
    /// A plugin listens to others, and hears nothing of visitors' requests.
    RequestsNotObserved,
    /// Anybody can send messages where the version before needed a proof.
    ProofDropped,
}

impl NoticeCode {
    /// Every kind of notice.
    pub const ALL: [Self; 10] = [
        Self::NeedlessGrant,
        Self::GrantWithoutExtension,
        Self::OptionalNotGranted,
        Self::ThemeNotChosen,
        Self::NeverAccepted,
        Self::EventsNotMatched,
        Self::EventsLeftOut,
        Self::NeverEmitted,
        Self::RequestsNotObserved,
        Self::ProofDropped,
    ];

    /// The stable name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NeedlessGrant => "needless-grant",
            Self::GrantWithoutExtension => "grant-without-extension",
            Self::OptionalNotGranted => "optional-not-granted",
            Self::ThemeNotChosen => "theme-not-chosen",
            Self::NeverAccepted => "never-accepted",
            Self::EventsNotMatched => "events-not-matched",
            Self::EventsLeftOut => "events-left-out",
            Self::NeverEmitted => "never-emitted",
            Self::RequestsNotObserved => "requests-not-observed",
            Self::ProofDropped => "proof-dropped",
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
                help: grant_help(policy, manifest),
            })),
            Err(missing) => problems.extend(not_granted(&file, policy, manifest, &missing)),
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

/// The problems that the extension of `manifest`, which is in `file`, requires `missing`, which
/// `policy` does not grant.
pub(super) fn not_granted(
    file: &Path,
    policy: &PolicySet,
    manifest: &Manifest,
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
        .help(Some(grant_help(policy, manifest)))
    };
    missing.iter().map(problem).collect()
}

/// How to grant everything that `manifest` requests.
fn grant_help(policy: &PolicySet, manifest: &Manifest) -> String {
    let advice = grant_advice(policy, manifest);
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

/// How to grant everything that `manifest` requests. `None` when `policy` grants all of it.
#[must_use]
pub fn grant_advice(policy: &PolicySet, manifest: &Manifest) -> Option<GrantAdvice> {
    let (id, requests) = (manifest.id(), &manifest.capabilities);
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
    let scripts = requests
        .contains_key(&Capability::AddScripts)
        .then(|| script_lines(&policy.scripts(id), &manifest.scripts));
    let lines = format!(
        "{head}{optional}[grants.\"{id}\"]\ncapabilities = [{}]{}",
        names.join(", "),
        scripts.unwrap_or_default()
    );
    Some(GrantAdvice { action, lines })
}

/// The lines that grant scripts: from what is `granted` already, or else from what is `wanted`.
fn script_lines(granted: &ScriptSources, wanted: &ScriptSources) -> String {
    let sources = if granted.is_empty() { wanted } else { granted };
    let sources: Vec<_> = sources.iter().map(|one| format!("\"{one}\"")).collect();
    if sources.is_empty() {
        "\n# Name the addresses that its scripts come from. Its publisher says which these are.\n\
         scripts = []"
            .to_owned()
    } else {
        format!("\nscripts = [{}]", sources.join(", "))
    }
}

//! What a site's policy and its extensions say about each other
//! (specs/021-extension-sandbox-host research R7; FR-013, FR-024, FR-025).

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use domain::extension::{Access, Capability, EXTENSIONS_DIRECTORY, Manifest, Need, PackagePath};
use domain::policy::{ExtensionId, Grants, PolicySet};
use domain::proposal::ScriptSources;
use domain::service::ServiceGrant;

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
    /// A child theme whose parent is not installed, or does not fit it. Only an install tells of this as a
    /// notice.
    ParentNeeded,
    /// A service that a plugin may call others beside, and that the site does not grant.
    ServiceNotGranted,
    /// A grant of a service that the plugin does not declare.
    NeedlessService,
    /// Settings files for an extension that is not installed.
    SettingsNotInstalled,
    /// The site has a search, and names no language whose rules there are.
    SearchWithoutRules,
    /// Visitors do not see a page that the site names for its front page.
    HiddenFrontPage,
    /// A template whose name looks like one that WhisperCMS chooses, and is none.
    TemplateNeverUsed,
    /// An item asks for a template that the site's theme does not offer for it.
    TemplateNotOffered,
    /// Visitors do not see what an entry of a menu leads to.
    HiddenMenuEntry,
    /// A menu is assigned to no location that is shown.
    MenuNotShown,
    /// A menu is assigned to a location that the site's theme does not have.
    LocationNotInTheme,
    /// A template of a theme reads a location that the theme does not declare.
    UndeclaredLocation,
    /// Visitors do not see a widget.
    HiddenWidget,
    /// Widgets are placed in a region that the site's theme does not have.
    RegionNotInTheme,
    /// A template of a theme reads a region that the theme does not declare.
    UndeclaredRegion,
    /// Content uses a component that no plugin of the site has.
    MissingComponent,
    /// What stands inside a component is not read as Markdown.
    InsideNotFormatted,
    /// Nothing shows a pattern.
    UnusedPattern,
    /// A template of the site's theme shows a component that the site does not have.
    ComponentFormNotUsed,
    /// The text of a picture is the name of its file.
    AltIsFileName,
    /// A decorative picture is all there is in a link.
    LinkWithoutName,
    /// A source of media cannot be used.
    LibraryNotUsable,
    /// Nothing uses a source of media.
    LibraryNotUsed,
    /// The site's theme shows no gallery, or no attachments, of items that have them.
    MediaNotShown,
    /// Rules of an extension for crawlers are not in robots.txt.
    DiscoveryNotUsed,
    /// Crawlers do not look for robots.txt where the site is.
    RobotsElsewhere,
    /// A template of a theme reads a value that some hosts for which the theme is meant do not have.
    LaterValue,
}

impl NoticeCode {
    /// Every kind of notice.
    pub const ALL: [Self; 37] = [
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
        Self::ParentNeeded,
        Self::ServiceNotGranted,
        Self::NeedlessService,
        Self::SettingsNotInstalled,
        Self::SearchWithoutRules,
        Self::HiddenFrontPage,
        Self::TemplateNeverUsed,
        Self::TemplateNotOffered,
        Self::HiddenMenuEntry,
        Self::MenuNotShown,
        Self::LocationNotInTheme,
        Self::UndeclaredLocation,
        Self::HiddenWidget,
        Self::RegionNotInTheme,
        Self::UndeclaredRegion,
        Self::MissingComponent,
        Self::InsideNotFormatted,
        Self::UnusedPattern,
        Self::ComponentFormNotUsed,
        Self::AltIsFileName,
        Self::LinkWithoutName,
        Self::LibraryNotUsable,
        Self::LibraryNotUsed,
        Self::MediaNotShown,
        Self::DiscoveryNotUsed,
        Self::RobotsElsewhere,
        Self::LaterValue,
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
            Self::ParentNeeded => "parent-needed",
            Self::ServiceNotGranted => "service-not-granted",
            Self::NeedlessService => "needless-service",
            Self::SettingsNotInstalled => "settings-not-installed",
            Self::SearchWithoutRules => "search-without-rules",
            Self::HiddenFrontPage => "hidden-front-page",
            Self::TemplateNeverUsed => "template-never-used",
            Self::TemplateNotOffered => "template-not-offered",
            Self::HiddenMenuEntry => "hidden-menu-entry",
            Self::MenuNotShown => "menu-not-shown",
            Self::LocationNotInTheme => "location-not-in-theme",
            Self::UndeclaredLocation => "undeclared-location",
            Self::HiddenWidget => "hidden-widget",
            Self::RegionNotInTheme => "region-not-in-theme",
            Self::UndeclaredRegion => "undeclared-region",
            Self::MissingComponent => "missing-component",
            Self::InsideNotFormatted => "inside-not-formatted",
            Self::UnusedPattern => "unused-pattern",
            Self::ComponentFormNotUsed => "component-form-not-used",
            Self::AltIsFileName => "alt-is-file-name",
            Self::LinkWithoutName => "link-without-name",
            Self::LibraryNotUsable => "library-not-usable",
            Self::LibraryNotUsed => "library-not-used",
            Self::MediaNotShown => "media-not-shown",
            Self::DiscoveryNotUsed => "discovery-not-used",
            Self::RobotsElsewhere => "robots-elsewhere",
            Self::LaterValue => "later-value",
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
        match Access::of(manifest, policy.grants_for(id)) {
            Ok(access) => {
                notices.extend(access.denied().iter().map(|capability| Notice {
                    code: NoticeCode::OptionalNotGranted,
                    file: file.clone(),
                    message: format!(
                        "the extension `{id}` can use the capability `{capability}`, to {}, and \
                         runs without it",
                        capability.allows()
                    ),
                    help: grant_help(policy, manifest),
                }));
                notices.extend(without_grant(&file, policy, manifest, &access));
            }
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
        notices.extend(needless_services(&file, policy, manifest));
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

/// The services that the plugin of `manifest`, which is in `file`, declares and may not call, though
/// `access` lets it call others.
fn without_grant(
    file: &Path,
    policy: &PolicySet,
    manifest: &Manifest,
    access: &Access,
) -> Vec<Notice> {
    if access.services().is_empty() {
        return Vec::new();
    }
    let declared = manifest.services.all().keys();
    let missing = declared.filter(|host| access.services().get(host).is_none());
    missing
        .map(|host| Notice {
            code: NoticeCode::ServiceNotGranted,
            file: file.to_owned(),
            message: format!(
                "the extension `{}` calls the service `{host}`, and the policy of this site does \
                 not grant it: every such call is refused",
                manifest.id()
            ),
            help: grant_help(policy, manifest),
        })
        .collect()
}

/// The services that `policy` grants the plugin of `manifest`, which is in `file`, and that it does not
/// declare.
fn needless_services(file: &Path, policy: &PolicySet, manifest: &Manifest) -> Vec<Notice> {
    let id = manifest.id();
    let granted = policy.grants_for(id).into_iter();
    let granted = granted.flat_map(|grants| grants.services().iter());
    let needless = granted.filter(|one| !manifest.services.all().contains_key(one.host()));
    needless
        .map(|one| Notice {
            code: NoticeCode::NeedlessService,
            file: file.to_owned(),
            message: format!(
                "the policy lets `{id}` call the service `{}`, which the extension does not declare",
                one.host()
            ),
            help: format!(
                "delete it from `services` of `[grants.\"{id}\"]` in the policy, or correct the host"
            ),
        })
        .collect()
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
    let grants = policy.grants_for(id);
    let access = Access::of(manifest, grants).ok();
    // Of services, one that is granted is enough for the capability, and not for the plugin.
    let whole = |access: &Access| {
        let services = manifest.services.all().keys();
        access.denied().is_empty()
            && services
                .filter(|host| access.services().get(host).is_none())
                .count()
                == 0
    };
    if access.as_ref().is_some_and(whole) {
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
        "{head}{optional}[grants.\"{id}\"]\ncapabilities = [{}]{}{}{}",
        names.join(", "),
        scripts.unwrap_or_default(),
        service_lines(grants, manifest),
        media_lines(grants, manifest)
    );
    Some(GrantAdvice { action, lines })
}

/// The line that grants every service that `manifest` declares, those that `grants` has as they are but
/// for the right to wait.
fn service_lines(grants: Option<&Grants>, manifest: &Manifest) -> String {
    let declared = manifest.services.all().iter();
    let services: Vec<_> = declared
        .map(|(host, service)| {
            let granted = grants.and_then(|grants| grants.services().get(host));
            ServiceGrant::wanted(host, service, granted).to_string()
        })
        .collect();
    if services.is_empty() {
        String::new()
    } else {
        format!("\nservices = [{}]", services.join(", "))
    }
}

/// The lines that let media come from the hosts that `grants` has, or else from those that `manifest` needs.
fn media_lines(grants: Option<&Grants>, manifest: &Manifest) -> String {
    let Some(provider) = &manifest.media else {
        return String::new();
    };
    let granted: Vec<_> = grants.map_or_default(|grants| grants.media().iter().collect());
    let hosts: Vec<_> = if granted.is_empty() {
        provider.hosts().into_iter().collect()
    } else {
        granted
    };
    // A brace is in no name of a host, so it begins a value.
    let note = if hosts.iter().any(|host| host.contains('{')) {
        "\n# Write what your site gives in `site.toml` in place of each name in braces."
    } else {
        ""
    };
    let hosts: Vec<_> = hosts.iter().map(|one| format!("\"{one}\"")).collect();
    format!("{note}\nmedia = [{}]", hosts.join(", "))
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

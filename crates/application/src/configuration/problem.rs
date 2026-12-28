//! Problems found in configuration, and how they are grouped by file (data-model.md).

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use super::Position;

/// The most problems kept for one file; the rest are only counted (FR-008).
pub const MAX_PROBLEMS_PER_FILE: usize = 50;

/// The kind of a problem. [`ProblemCode::as_str`] gives the stable kebab-case name used in
/// reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProblemCode {
    /// The file is not valid TOML.
    Syntax,
    /// The file is not UTF-8.
    NotUtf8,
    /// The file starts with a byte-order mark.
    ByteOrderMark,
    /// The file is larger than allowed: 4 MiB for `site.toml`, 1 MiB for others.
    TooLarge,
    /// The file is a link where links are refused.
    IsLink,
    /// The file does not exist.
    NotFound,
    /// The file cannot be read.
    Unreadable,
    /// The file's schema version is not supported.
    UnsupportedSchema,
    /// A setting the schema does not have.
    UnknownSetting,
    /// A site setting in local instance settings.
    SiteSettingInLocalSettings,
    /// A required setting is missing.
    MissingSetting,
    /// An extension declares more settings than one may have (specs/029-extension-configuration).
    TooManySettings,
    /// The values of an extension's settings take more than they may
    /// (specs/029-extension-configuration).
    SettingsTooLarge,
    /// A settings file is for an environment that the site does not have, or a setting names one.
    UnknownEnvironment,
    /// It is not clear which environment search engines may list (specs/038-sitemaps-discovery).
    NoPublicEnvironment,
    /// A setting has the wrong kind of value.
    WrongType,
    /// A setting's value breaks its rule.
    InvalidValue,
    /// Two environments name the same branch.
    DuplicateBranch,
    /// An address contains credentials.
    CredentialInAddress,
    /// An address uses an unencrypted protocol.
    InsecureAddress,
    /// A policy names an action that is not in the catalogue.
    UnknownAction,
    /// A policy names a role that is not defined.
    UnknownRole,
    /// A role is defined more than once.
    DuplicateRole,
    /// An identity is defined more than once.
    DuplicateIdentity,
    /// Roles include each other.
    RoleCycle,
    /// A role is given to a kind of identity that may never be allowed one of its actions.
    ForbiddenGrant,
    /// A site action is limited by an item condition.
    ConditionOnSiteAction,
    /// No enabled admin may change policy.
    NoAdministrator,
    /// A policy file's `kind` is not one this release reads.
    UnsupportedKind,
    /// The policy directory holds something that is not a policy file.
    UnexpectedFile,
    /// A Cedar file is not valid Cedar.
    CedarSyntax,
    /// A Cedar policy does not validate against the schema, or breaks a policy rule.
    CedarInvalid,
    /// A content file does not start with front matter, or never closes it.
    MissingFrontMatter,
    /// A field of the other kind of content: `sticky` on a page, `parent` on a post.
    FieldOfOtherKind,
    /// Two posts, or two pages with the same parent, share a slug.
    DuplicateSlug,
    /// Two content files whose paths differ only in case or Unicode composed form.
    DuplicatePath,
    /// An author who is not an admin in the policy.
    UnknownAuthor,
    /// A parent that is not a page.
    UnknownParent,
    /// A setting that names a page that is not there.
    UnknownPage,
    /// A location with a menu that the site does not have.
    UnknownMenu,
    /// A widget that no installed plugin offers (specs/035-theme-regions-widgets).
    UnknownWidget,
    /// HTML of a widget that content of the site may not have, or with an `id`.
    WidgetHtml,
    /// An entry of a menu that names an item that is not there.
    UnknownItem,
    /// A page that is its own ancestor.
    PageCycle,
    /// A page more than ten levels deep.
    PageTooDeep,
    /// A term reference, or the default category, that names no defined term.
    UnknownTerm,
    /// A slug that is the last slug of several terms.
    AmbiguousTerm,
    /// A term definition whose parent is not defined.
    MissingParent,
    /// A term defined twice, or an item naming one term twice.
    DuplicateTerm,
    /// A taxonomy field on a kind it does not classify, a nested path in a flat taxonomy, or a
    /// reference to an item of a kind its field does not take.
    WrongKind,
    /// A reference field naming no item.
    UnknownReference,
    /// A taxonomy declared with a name the front matter already uses, or a built-in one's.
    ReservedName,
    /// A permalink structure that cannot name each item (specs/014-permalinks-url-resolution).
    BadStructure,
    /// Two address bases that are the same.
    SameBase,
    /// Two items, or an item and a term's archive or a listing, with one address.
    AddressCollision,
    /// An item whose address has the shape of an archive or a numbered page, or lies under an
    /// archive base.
    ReservedAddress,
    /// A post that needs a category for its address and has none.
    NoAddress,
    /// Declared redirects that lead to one another, or too many in a row
    /// (specs/015-redirects).
    RedirectLoop,
    /// Two declared redirects from one address.
    DuplicateRedirect,
    /// A declared redirect from or to an address it may not have.
    BadRedirect,
    /// A declared redirect from the address of an item, a term's archive, or a listing.
    RedirectHidesContent,
    /// A link to a content file that does not exist (specs/016-content-rendering).
    UnknownLink,
    /// A link or image whose address leads nowhere, or where content may not lead.
    BadLink,
    /// A picture has neither a text nor the statement that it is decorative (specs/037-media-references).
    MissingAlt,
    /// A file in `media/` that is not there, or that visitors do not get.
    UnknownMedia,
    /// A source of media that `site.toml` does not name.
    UnknownLibrary,
    /// A medium of a sort that its place does not take.
    WrongMedia,
    /// HTML in content that the site does not permit.
    HtmlNotPermitted,
    /// Content that would take too long to render, or a module that would take too long to check.
    TooComplex,
    /// Two publishers have one key (specs/020-extension-packages).
    DuplicateKey,
    /// A file of a package with a name that not every platform can hold.
    BadFileName,
    /// A package with more files than one may have.
    TooManyFiles,
    /// A file that a package must have, or that its list names, is not there.
    MissingFile,
    /// A file of a package is not the one that was signed.
    ChangedFile,
    /// A file of a package that its list does not name.
    UnlistedFile,
    /// The list of a package's files is not in its one form.
    BadFileList,
    /// A package without a signature.
    Unsigned,
    /// A signature that was not made of this list, for an extension package.
    BadSignature,
    /// The policy does not name the publisher of a package.
    UnknownPublisher,
    /// A package is signed with a key that the policy does not give to its publisher.
    UntrustedKey,
    /// A package that is not in the folder that belongs to it.
    WrongPlace,
    /// A setting that this version of WhisperCMS does not support yet.
    NotSupportedYet,
    /// An extension that this version of WhisperCMS cannot run.
    IncompatibleHost,
    /// A module that is not valid WebAssembly 2.0.
    BadModule,
    /// A WebAssembly component where a module is required.
    ModuleIsComponent,
    /// A plugin with templates or assets.
    PluginWithPresentation,
    /// An install was stopped while it replaced a package.
    UnfinishedInstall,
    /// A capability that this version of WhisperCMS does not have (specs/021-extension-sandbox-host).
    UnknownCapability,
    /// A module that runs code by being loaded.
    StartSection,
    /// A module whose memory begins larger than an extension may have.
    MemoryTooLarge,
    /// A module that imports what the host interface does not have.
    UnknownImport,
    /// A module with an import or an entry point of another type than the host interface has.
    WrongImportType,
    /// A module that uses a capability which its manifest does not request.
    CapabilityNotRequested,
    /// A module that exports something for the host which the host does not know.
    UnknownEntryPoint,
    /// A module that calls functions which read its memory, and exports none.
    NoMemory,
    /// An extension without a capability that it requires.
    CapabilityNotGranted,
    /// A plugin that requires an event of another that does not fit (specs/081-plugin-events).
    EventsNotMatched,
    /// An extension that failed when it was tried at the start.
    FailedStart,
    /// An event that this version of WhisperCMS does not have (specs/022-event-bus-phases).
    UnknownEvent,
    /// An event that a manifest names twice.
    DuplicateEvent,
    /// A theme that subscribes to events, which only plugins do.
    ThemeEvents,
    /// An event of plugins that a manifest does not declare or name as it must (specs/081-plugin-events).
    PluginEvent,
    /// An endpoint that a manifest does not declare as it must (specs/027-plugin-endpoints).
    Endpoint,
    /// A manifest that declares endpoints, and a module that exports no handler for them.
    EndpointsWithoutHandler,
    /// A module that exports a handler of endpoints, and a manifest that declares none.
    HandlerWithoutEndpoints,
    /// A service that a manifest does not declare as it must (specs/028-outbound-network).
    Service,
    /// A manifest that declares services, and a module that exports no handler for outcomes.
    ServicesWithoutHandler,
    /// A module that exports a handler of outcomes, and a manifest that declares no service.
    HandlerWithoutServices,
    /// A manifest that subscribes to events, and a module that exports no handler for them.
    EventsWithoutHandler,
    /// A module that exports a handler of events, and a manifest that subscribes to none.
    HandlerWithoutEvents,
    /// A template language that this version does not offer, one in a plugin, or none for a theme that has templates (specs/023-template-engine).
    TemplateLanguage,
    /// A template that cannot be read: a tag not closed, an expression that is not valid, or tags nested too deeply.
    TemplateSyntax,
    /// A tag, call, filter, or test that templates do not have, or must not use.
    TemplateUnknownTag,
    /// A value where no escaping is safe, such as inside `<script>` or an unquoted attribute.
    TemplateUnsafePlace,
    /// A template that asks for a value to be output without escaping.
    TemplateUnsafeOutput,
    /// Branches, loops, or blocks of a template that end in different places of the HTML.
    TemplateBranches,
    /// A partial, layout, or block of a layout that the theme does not have.
    TemplateMissing,
    /// Templates that include or build on each other in a circle.
    TemplateCircle,
    /// A block that a template defines twice.
    TemplateBlockTwice,
    /// Partials and layouts nested more deeply than templates may be.
    TemplateTooDeep,
    /// A template larger than a template may be.
    TemplateTooLarge,
    /// A theme with more templates than a theme may have.
    TemplateTooMany,
    /// A template that is not UTF-8.
    TemplateEncoding,
    /// A file in `templates/` whose name does not end in `.html`.
    TemplateNotHtml,
    /// A theme has a route for feeds without a template of XML, or the reverse.
    FeedTemplate,
    /// A theme that leaves the choice of templates to the host, and has no `templates/index.html`
    /// (specs/032-default-theme).
    HierarchyWithoutIndex,
    /// A theme that offers authors a template which it does not have, or which makes a feed.
    OfferWithoutTemplate,
    /// A template that names an asset which the theme does not have (specs/025-theme-runtime).
    TemplateAssetMissing,
    /// An asset whose name does not end as those of the types that assets may have.
    AssetType,
    /// A plugin that has routes, which only themes have (specs/025-theme-runtime).
    PluginRoutes,
    /// A plugin that says something about templates, which only themes have.
    PluginTemplates,
    /// A mistake in the plain form of a component (specs/036-content-components).
    ComponentForm,
    /// A mistake in an address of a plugin that provides media (specs/037-media-references).
    MediaAddress,
    /// A tag of a plugin that has no such component (specs/036-content-components).
    UnknownComponent,
    /// A tag that two plugins of the site have.
    ComponentTaken,
    /// A value that a component does not have, or one that is given twice.
    UnknownValue,
    /// A value that does not fit what its component declares.
    InvalidComponentValue,
    /// A value that a component needs.
    MissingValue,
    /// A component that is not closed, has no beginning, or stands where it cannot.
    MisplacedComponent,
    /// A pattern that is not there.
    UnknownPattern,
    /// A pattern that shows itself.
    PatternLoop,
    /// More components or patterns than one body can show.
    TooManyComponents,
    /// A pattern with front matter.
    PatternFrontMatter,
    /// A plugin that says what it accepts, which only themes do (specs/026-plugin-response-proposals).
    PluginAccepts,
    /// A route that is not written as routes are.
    RouteSyntax,
    /// A route for a method that routes do not have.
    RouteMethod,
    /// A route for a page kind that there is not.
    RouteKind,
    /// A second route for the same pages or addresses.
    RouteTwice,
    /// A route some of whose addresses are also those of another one.
    RouteOverlap,
    /// A route for addresses that are the host's.
    RouteReserved,
    /// A theme with more routes than a theme may have.
    RouteTooMany,
    /// A theme without a route for the pages that no other one answers.
    RouteFallback,
    /// A module that uses or offers what only another kind of extension may.
    NotForKind,
    /// A theme whose module exports no handler for its routes.
    RoutesWithoutHandler,
    /// What only a child theme has, in an extension that is none (specs/033-child-themes).
    NotAChild,
    /// A child theme with a module, or with what only code has a use for.
    ChildWithCode,
    /// A theme that names itself as its parent.
    OwnParent,
    /// The parent of a child theme is not installed.
    ParentNotInstalled,
    /// The parent of a child theme cannot be loaded.
    ParentRefused,
    /// The parent of a child theme is a plugin.
    ParentNotATheme,
    /// The parent of a child theme is a child itself.
    ParentHasParent,
    /// The parent of a child theme has a version that the child does not work with.
    ParentVersion,
    /// A file of a child theme has the name of one of its parent but for capitals.
    CaseDiffers,
    /// A child theme declares a setting that its parent has too.
    SettingTaken,
    /// The site names a theme that is not installed.
    ThemeNotInstalled,
    /// The site names a plugin as its theme.
    ThemeNotATheme,
    /// The site names a theme that cannot be loaded.
    ThemeRefused,
    /// `site.plugin_order` names a plugin that is not installed (specs/026-plugin-response-proposals).
    PluginNotInstalled,
    /// `site.plugin_order` names a theme.
    NotAPlugin,
    /// An address of the theme's own is also one of the site.
    RouteTaken,
    /// Content has the address where the files of the theme are.
    AssetsTaken,
}

impl ProblemCode {
    /// The code's name in reports, such as `unknown-setting`.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "one line for each code")]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::NotUtf8 => "not-utf8",
            Self::ByteOrderMark => "byte-order-mark",
            Self::TooLarge => "too-large",
            Self::IsLink => "is-link",
            Self::NotFound => "not-found",
            Self::Unreadable => "unreadable",
            Self::UnsupportedSchema => "unsupported-schema",
            Self::UnknownSetting => "unknown-setting",
            Self::SiteSettingInLocalSettings => "site-setting-in-local-settings",
            Self::MissingSetting => "missing-setting",
            Self::TooManySettings => "too-many-settings",
            Self::SettingsTooLarge => "settings-too-large",
            Self::UnknownEnvironment => "unknown-environment",
            Self::NoPublicEnvironment => "no-public-environment",
            Self::WrongType => "wrong-type",
            Self::InvalidValue => "invalid-value",
            Self::DuplicateBranch => "duplicate-branch",
            Self::CredentialInAddress => "credential-in-address",
            Self::InsecureAddress => "insecure-address",
            Self::UnknownAction => "unknown-action",
            Self::UnknownRole => "unknown-role",
            Self::DuplicateRole => "duplicate-role",
            Self::DuplicateIdentity => "duplicate-identity",
            Self::RoleCycle => "role-cycle",
            Self::ForbiddenGrant => "forbidden-grant",
            Self::ConditionOnSiteAction => "condition-on-site-action",
            Self::NoAdministrator => "no-administrator",
            Self::UnsupportedKind => "unsupported-kind",
            Self::UnexpectedFile => "unexpected-file",
            Self::CedarSyntax => "cedar-syntax",
            Self::CedarInvalid => "cedar-invalid",
            Self::MissingFrontMatter => "missing-front-matter",
            Self::FieldOfOtherKind => "field-of-other-kind",
            Self::DuplicateSlug => "duplicate-slug",
            Self::DuplicatePath => "duplicate-path",
            Self::UnknownAuthor => "unknown-author",
            Self::UnknownParent => "unknown-parent",
            Self::UnknownPage => "unknown-page",
            Self::UnknownMenu => "unknown-menu",
            Self::UnknownWidget => "unknown-widget",
            Self::WidgetHtml => "widget-html",
            Self::UnknownItem => "unknown-item",
            Self::PageCycle => "page-cycle",
            Self::PageTooDeep => "page-too-deep",
            Self::UnknownTerm => "unknown-term",
            Self::AmbiguousTerm => "ambiguous-term",
            Self::MissingParent => "missing-parent",
            Self::DuplicateTerm => "duplicate-term",
            Self::WrongKind => "wrong-kind",
            Self::UnknownReference => "unknown-reference",
            Self::ReservedName => "reserved-name",
            Self::BadStructure => "bad-structure",
            Self::SameBase => "same-base",
            Self::AddressCollision => "address-collision",
            Self::ReservedAddress => "reserved-address",
            Self::NoAddress => "no-address",
            Self::RedirectLoop => "redirect-loop",
            Self::DuplicateRedirect => "duplicate-redirect",
            Self::BadRedirect => "bad-redirect",
            Self::RedirectHidesContent => "redirect-hides-content",
            Self::UnknownLink => "unknown-link",
            Self::BadLink => "bad-link",
            Self::MissingAlt => "missing-alt",
            Self::UnknownMedia => "unknown-media",
            Self::UnknownLibrary => "unknown-library",
            Self::WrongMedia => "wrong-media",
            Self::HtmlNotPermitted => "html-not-permitted",
            Self::TooComplex => "too-complex",
            Self::DuplicateKey => "duplicate-key",
            Self::BadFileName => "bad-file-name",
            Self::TooManyFiles => "too-many-files",
            Self::MissingFile => "missing-file",
            Self::ChangedFile => "changed-file",
            Self::UnlistedFile => "unlisted-file",
            Self::BadFileList => "bad-file-list",
            Self::Unsigned => "unsigned",
            Self::BadSignature => "bad-signature",
            Self::UnknownPublisher => "unknown-publisher",
            Self::UntrustedKey => "untrusted-key",
            Self::WrongPlace => "wrong-place",
            Self::NotSupportedYet => "not-supported-yet",
            Self::IncompatibleHost => "incompatible-host",
            Self::BadModule => "bad-module",
            Self::ModuleIsComponent => "module-is-component",
            Self::PluginWithPresentation => "plugin-with-presentation",
            Self::UnfinishedInstall => "unfinished-install",
            Self::UnknownCapability => "unknown-capability",
            Self::StartSection => "start-section",
            Self::MemoryTooLarge => "memory-too-large",
            Self::UnknownImport => "unknown-import",
            Self::WrongImportType => "wrong-import-type",
            Self::CapabilityNotRequested => "capability-not-requested",
            Self::UnknownEntryPoint => "unknown-entry-point",
            Self::NoMemory => "no-memory",
            Self::CapabilityNotGranted => "capability-not-granted",
            Self::EventsNotMatched => "events-not-matched",
            Self::FailedStart => "failed-start",
            Self::UnknownEvent => "unknown-event",
            Self::DuplicateEvent => "duplicate-event",
            Self::ThemeEvents => "theme-events",
            Self::PluginEvent => "plugin-event",
            Self::Endpoint => "endpoint",
            Self::EndpointsWithoutHandler => "endpoints-without-handler",
            Self::HandlerWithoutEndpoints => "handler-without-endpoints",
            Self::Service => "service",
            Self::ServicesWithoutHandler => "services-without-handler",
            Self::HandlerWithoutServices => "handler-without-services",
            Self::EventsWithoutHandler => "events-without-handler",
            Self::HandlerWithoutEvents => "handler-without-events",
            Self::TemplateLanguage => "template-language",
            Self::TemplateSyntax => "template-syntax",
            Self::TemplateUnknownTag => "template-unknown-tag",
            Self::TemplateUnsafePlace => "template-unsafe-place",
            Self::TemplateUnsafeOutput => "template-unsafe-output",
            Self::TemplateBranches => "template-branches",
            Self::TemplateMissing => "template-missing",
            Self::TemplateCircle => "template-circle",
            Self::TemplateBlockTwice => "template-block-twice",
            Self::TemplateTooDeep => "template-too-deep",
            Self::TemplateTooLarge => "template-too-large",
            Self::TemplateTooMany => "template-too-many",
            Self::TemplateEncoding => "template-encoding",
            Self::TemplateNotHtml => "template-not-html",
            Self::FeedTemplate => "feed-template",
            Self::HierarchyWithoutIndex => "hierarchy-without-index",
            Self::OfferWithoutTemplate => "offer-without-template",
            Self::TemplateAssetMissing => "template-asset-missing",
            Self::AssetType => "asset-type",
            Self::PluginRoutes => "plugin-routes",
            Self::PluginTemplates => "plugin-templates",
            Self::ComponentForm => "component-form",
            Self::MediaAddress => "media-address",
            Self::UnknownComponent => "unknown-component",
            Self::ComponentTaken => "component-taken",
            Self::UnknownValue => "unknown-value",
            Self::InvalidComponentValue => "invalid-component-value",
            Self::MissingValue => "missing-value",
            Self::MisplacedComponent => "misplaced-component",
            Self::UnknownPattern => "unknown-pattern",
            Self::PatternLoop => "pattern-loop",
            Self::TooManyComponents => "too-many-components",
            Self::PatternFrontMatter => "pattern-front-matter",
            Self::PluginAccepts => "plugin-accepts",
            Self::RouteSyntax => "route-syntax",
            Self::RouteMethod => "route-method",
            Self::RouteKind => "route-kind",
            Self::RouteTwice => "route-twice",
            Self::RouteOverlap => "route-overlap",
            Self::RouteReserved => "route-reserved",
            Self::RouteTooMany => "route-too-many",
            Self::RouteFallback => "route-fallback",
            Self::NotForKind => "not-for-kind",
            Self::RoutesWithoutHandler => "routes-without-handler",
            Self::NotAChild => "not-a-child",
            Self::ChildWithCode => "child-with-code",
            Self::OwnParent => "own-parent",
            Self::ParentNotInstalled => "parent-not-installed",
            Self::ParentRefused => "parent-refused",
            Self::ParentNotATheme => "parent-not-a-theme",
            Self::ParentHasParent => "parent-has-parent",
            Self::ParentVersion => "parent-version",
            Self::CaseDiffers => "case-differs",
            Self::SettingTaken => "setting-taken",
            Self::ThemeNotInstalled => "theme-not-installed",
            Self::ThemeNotATheme => "theme-not-a-theme",
            Self::ThemeRefused => "theme-refused",
            Self::PluginNotInstalled => "plugin-not-installed",
            Self::NotAPlugin => "not-a-plugin",
            Self::RouteTaken => "route-taken",
            Self::AssetsTaken => "assets-taken",
        }
    }
}

impl fmt::Display for ProblemCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One defect in one file. No field ever contains a setting's value (research R2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// What kind of problem it is.
    pub code: ProblemCode,
    /// The file it is in, or [`COMMAND_LINE`] for a value given as an option or variable.
    pub file: PathBuf,
    /// Where in the file, when known.
    pub position: Option<Position>,
    /// The setting's full dotted name, when the problem is about one setting.
    pub setting: Option<String>,
    /// What is wrong, in one sentence.
    pub message: String,
    /// What was expected, when that helps.
    pub expected: Option<String>,
    /// How to fix it, when there is a specific fix.
    pub help: Option<String>,
}

/// The "file" of problems with values given as command-line options or environment variables.
pub const COMMAND_LINE: &str = "<command line or environment>";

impl Problem {
    /// A problem of kind `code` in `file`, with no position, setting, expectation, or help.
    #[must_use]
    pub fn new(code: ProblemCode, file: &Path, message: impl Into<String>) -> Self {
        Self {
            code,
            file: file.to_path_buf(),
            position: None,
            setting: None,
            message: message.into(),
            expected: None,
            help: None,
        }
    }

    /// This problem at `position`.
    #[must_use]
    pub const fn at(mut self, position: Position) -> Self {
        self.position = Some(position);
        self
    }

    /// This problem about `setting`.
    #[must_use]
    pub fn setting(mut self, setting: impl Into<String>) -> Self {
        self.setting = Some(setting.into());
        self
    }

    /// This problem, saying what was expected.
    #[must_use]
    pub fn expected(mut self, expected: impl Into<String>) -> Self {
        self.expected = Some(expected.into());
        self
    }

    /// This problem, with help on fixing it, if any.
    #[must_use]
    pub fn help(mut self, help: Option<String>) -> Self {
        self.help = help;
        self
    }
}

/// The problems of one file, in position order (problems without a position last), at most
/// [`MAX_PROBLEMS_PER_FILE`] of them, with a count of those left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problems {
    kept: Vec<Problem>,
    omitted: usize,
}

impl Problems {
    /// Sorts `problems` and keeps the first [`MAX_PROBLEMS_PER_FILE`].
    #[must_use]
    pub fn new(mut problems: Vec<Problem>) -> Self {
        problems.sort_by_key(|p| (p.position.is_none(), p.position));
        let omitted = problems.len().saturating_sub(MAX_PROBLEMS_PER_FILE);
        problems.truncate(MAX_PROBLEMS_PER_FILE);
        Self {
            kept: problems,
            omitted,
        }
    }

    /// The problems kept, in order.
    pub fn iter(&self) -> impl Iterator<Item = &Problem> {
        self.kept.iter()
    }

    /// How many problems were found but not kept.
    #[must_use]
    pub const fn omitted(&self) -> usize {
        self.omitted
    }

    /// How many problems were found, kept or not.
    #[must_use]
    pub const fn total(&self) -> usize {
        self.kept.len() + self.omitted
    }
}

/// Configuration that cannot be used: every problem found, grouped by file in the order the files
/// were first named.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{}", Summary(self))]
pub struct Invalid {
    /// Each file and its problems.
    pub files: Vec<(PathBuf, Problems)>,
}

impl Invalid {
    /// Groups `problems` by file.
    #[must_use]
    pub fn new(problems: Vec<Problem>) -> Self {
        let mut groups: Vec<(PathBuf, Vec<Problem>)> = Vec::new();
        let mut index: HashMap<PathBuf, usize> = HashMap::new();
        for problem in problems {
            if let Some((_, group)) = index.get(&problem.file).and_then(|&i| groups.get_mut(i)) {
                group.push(problem);
            } else {
                index.insert(problem.file.clone(), groups.len());
                groups.push((problem.file.clone(), vec![problem]));
            }
        }
        Self {
            files: groups
                .into_iter()
                .map(|(file, group)| (file, Problems::new(group)))
                .collect(),
        }
    }

    /// One problem.
    #[must_use]
    pub fn one(problem: Problem) -> Self {
        Self::new(vec![problem])
    }

    /// How many problems were found in all files.
    #[must_use]
    pub fn total(&self) -> usize {
        self.files
            .iter()
            .map(|(_, problems)| problems.total())
            .sum()
    }

    /// Whether a file could not be read, which may pass, rather than that something in one is wrong.
    #[must_use]
    pub fn is_unread(&self) -> bool {
        let mut problems = self.files.iter().flat_map(|(_, problems)| problems.iter());
        problems.any(|problem| problem.code == ProblemCode::Unreadable)
    }

    /// `<subject> is invalid (N problems in M files)`, such as `policy is invalid (1 problem in
    /// 1 file)`, or `are invalid` when the subject names several things. The error's own
    /// message uses the subject `configuration`.
    #[must_use]
    pub fn summary(&self, subject: &str) -> String {
        let problems = self.total();
        let files = self.files.len();
        format!(
            "{subject} {} invalid ({problems} {} in {files} {})",
            if subject.contains(" and ") || subject.ends_with('s') {
                "are"
            } else {
                "is"
            },
            plural(problems, "problem", "problems"),
            plural(files, "file", "files")
        )
    }
}

/// `configuration is invalid (N problems in M files)`.
struct Summary<'a>(&'a Invalid);

impl fmt::Display for Summary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.summary("configuration"))
    }
}

/// `one` when `count` is 1, else `many`.
const fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}

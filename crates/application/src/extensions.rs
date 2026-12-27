//! Extension packages: the one check that sealing, installing, and loading share, and the use cases
//! around it (Principle IX; specs/020-extension-packages).
//!
//! Only [`check_package`], [`check_installed`], and [`load_installed`] make a [`CheckedPackage`], so
//! nothing is installed or loaded that was not checked completely, and its files are had through
//! [`CheckedPackage::read`], which gives only what was checked.
//!
//! The code of an extension runs in [`load_installed`], which tries each once, and in [`invoke`],
//! and nowhere else: in a [`Sandbox`], with what its [`LoadedExtension::access`] allows
//! (specs/021-extension-sandbox-host).

mod accepts;
mod build;
mod check;
mod child;
mod commit;
mod components;
mod contents;
mod crawlers;
mod declared_endpoints;
mod declared_services;
mod emitting;
mod endpoints;
mod events;
mod handing;
mod install;
mod installed;
mod invoke;
mod load;
mod manifest;
mod matching;
mod offered;
pub mod outbound;
mod parent;
mod plugin_events;
mod ports;
mod provider;
mod reading;
pub(crate) mod requests;
mod review;
mod routes;
mod sandbox;
mod seal;
mod settings;
pub mod starter;
mod tables;
mod templates;
mod toolchain;
mod trial;
mod waits;

pub use build::{BuildError, BuildPorts, BuildReport, build};
pub use check::{
    CheckError, CheckPorts, CheckedPackage, Operation, Trust, check_package, first_problem,
    parse_manifest,
};
pub use child::{AuthorPorts, build_child, project_parts, theme_parts};
pub use commit::CommitPackages;
pub use components::{COMPONENT_SCHEMA, component_declarations};
pub(crate) use contents::at;
pub use crawlers::crawler_declaration;
pub use declared_endpoints::ENDPOINTS_SCHEMA;
pub use declared_services::SERVICES_SCHEMA;
pub use endpoints::{
    EndpointAsked, EndpointOutcome, Keys, Need, Registered, SecretProblem, SecretWarning,
    endpoint_table, take_secrets,
};
pub use events::{
    AnswerFacts, Answered, Applied, EventBus, Filtering, LeftOut, Observed, Proposed,
    RequestEvents, RequestFacts, RequestPhases, SentFacts, TraceHeaders, Unanswered,
    plugin_events_left_out, subscriptions, subscriptions_left_out,
};
pub use install::{InstallError, InstallOutcome, Installation, Installed, install_package};
pub use installed::{InstalledExtensions, RefusedPackage, check_installed};
pub use invoke::{Invocable, InvokePorts, Invoked, Judged, invoke, invoke_judged, invoke_observed};
pub use load::{LoadPorts, LoadedChild, LoadedExtension, LoadedExtensions, load_installed};
pub use manifest::{MANIFEST_SCHEMA, RESERVED_MANIFEST_SETTINGS};
pub use matching::{Settled, Unfit, requests_not_observed, review_events, settle};
pub use offered::{LOCATION_SCHEMA, OFFER_SCHEMA, REGION_SCHEMA, WIDGET_SCHEMA};
pub(crate) use parent::{DEFAULTS, PARENT_ID, PARENT_VERSION};
pub use plugin_events::{EMITS_SCHEMA, LISTENS_SCHEMA};
pub use ports::{
    Entries, FolderError, ModuleError, ModuleReader, PackageFiles, PackageFolder, PackagePlace,
    PackageSeal, PlaceError,
};
pub use provider::{MEDIA_SCHEMA, media_declaration};
pub use reading::{NoReading, Reading};
pub use requests::CAPABILITY_SCHEMA;
pub use review::{GrantAdvice, Notice, NoticeCode, grant_advice, review_grants};
pub use sandbox::{
    Call, During, EndpointCall, ExtensionState, ExtensionStates, Invocation, LineLevel, LogLine,
    LookupRefusal, NoSurroundings, Occurrence, OutcomeCall, Reply, RouteCall, Sandbox,
    SandboxError, Spent, Surroundings,
};
pub use seal::{SealError, SealOutcome, Sealed, seal_package, try_templates};
pub(crate) use settings::child_defaults;
pub use settings::{
    CheckedSettings, InEnvironment, SETTING_SCHEMA, SETTINGS_FILE_SCHEMA, SettingMedium,
    SettingsFiles, SettingsReview, SiteSettings, VALUE_SCHEMA, check_settings, declarations,
    review_media, trial_settings,
};
pub(crate) use templates::{
    DISCOVERY, MEDIA_LISTS, Places, later_values, never_used, not_offered, unmatched,
};
pub use toolchain::{RawSettings, Toolchain, ToolchainError};
pub use trial::{
    Addressed, StepReport, TrialLoadPorts, TrialPackage, TrialPorts, TrialReport, TrialSite,
    load as load_trial, load_child as load_child_trial, page_names, run as run_trial,
    run_plugin as run_plugin_trial, run_theme as run_theme_trial,
};

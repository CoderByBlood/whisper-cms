//! Site configuration and local instance settings: their schemas, validation, and the use cases
//! that load them and create new sites (Principles X and XI; specs/004-site-configuration).
//!
//! Files reach this module as format-neutral [`SourceFile`]s through the [`ConfigurationFiles`]
//! port, so the file format stays in its adapter (research R1). Problems never contain setting
//! values (research R2).

mod add_theme;
mod discovery;
mod document;
mod feeds;
pub(crate) mod fields;
mod front_page;
mod html;
mod ingress;
mod init;
mod library;
pub(crate) mod load;
mod locate;
mod menus;
mod outbound;
mod permalinks;
mod ports;
mod problem;
pub(crate) mod redirects;
mod regions;
pub(crate) mod robots;
mod schema;
mod search;
mod serving;
mod types;
pub(crate) mod validate;
pub(crate) mod walk;
mod way;

pub use add_theme::{AddThemeError, Change, NewTheme, ThemeAdded, add_theme};
pub use document::{Key, Node, Position, SourceFile, Value};
pub use init::{CreatedSite, InitError, NewSite, init, starter_title};
pub use load::{
    LoadedConfiguration, Origin, Overrides, SettingsLocation, load, load_settings, load_site,
    load_site_at,
};
pub use locate::located;
pub use outbound::{OutboundProxy, ProxyOrigin, ProxyWarning, outbound_proxy};
pub use ports::{
    ConfigurationFiles, InitializeError, Links, NotAdded, Prepared, ReadError,
    RepositoryInitializer, ThemeSettingFile, WriteError, WriteErrorKind,
};
pub use problem::{COMMAND_LINE, Invalid, MAX_PROBLEMS_PER_FILE, Problem, ProblemCode, Problems};
pub use robots::DISCOVERY_SCHEMA;
pub use schema::{
    CORS_SCHEMA, CRAWLER_SCHEMA, FIELD_SCHEMA, Field, FieldKind, LIBRARY_SCHEMA, MENU_ENTRY_SCHEMA,
    REDIRECT_SCHEMA, SETTINGS_SCHEMA, SITE_SCHEMA, TAXONOMY_SCHEMA, TYPE_SCHEMA, WIDGET_SCHEMA,
};
pub use validate::{validate_settings, validate_site};
pub use way::check_serving_way;

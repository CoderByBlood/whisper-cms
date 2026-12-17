//! The TOML adapter for configuration files: parsing to the application's format-neutral
//! documents, the file rules (size, UTF-8, byte-order mark, links), rendering new files with
//! comments, and the platform's default settings location (specs/004-site-configuration).

mod files;
mod location;
mod parse;
mod render;

pub use files::{MAX_FILE_SIZE, TomlFiles};
pub use location::{Platform, default_settings_path};
pub use parse::parse;
pub use render::{
    render_identities, render_roles, render_settings, render_signers, render_site_configuration,
};

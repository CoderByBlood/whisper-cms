//! The TOML and YAML adapter for configuration files and content front matter: parsing to the application's format-neutral
//! documents, the file rules (size, UTF-8, byte-order mark, links), rendering new files with
//! comments, and the platform's default settings location (specs/004-site-configuration).

mod content;
mod files;
mod front_matter;
mod location;
mod package;
mod parse;
mod render;
mod template_context;
mod test_file;
mod theme_setting;
mod yaml;

pub use content::ContentDirectory;
pub use files::{MAX_FILE_SIZE, MAX_SITE_FILE_SIZE, TomlFiles};
pub use front_matter::DocumentFrontMatter;
pub use location::{Platform, default_settings_path, standard_keys_folder};
pub use package::PackageFolder;
pub use parse::parse;
pub use render::{
    render_identities, render_roles, render_settings, render_signers, render_site_configuration,
};
pub use template_context::template_context;
pub use test_file::{TestFileProblem, WrittenProposal, test_file};
pub use yaml::{MAX_YAML_DEPTH, parse_yaml};

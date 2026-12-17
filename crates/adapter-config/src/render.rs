//! New configuration files, with a comment explaining every setting.

use std::fmt::Write as _;

use application::configuration::{Field, SETTINGS_SCHEMA, SITE_SCHEMA};
use domain::configuration::{InstanceSettings, RepositorySource, SiteConfiguration};

/// The starter site configuration for `site`: every setting with a comment saying what it is,
/// and commented-out examples of a description and a second environment.
#[must_use]
pub fn render_site_configuration(site: &SiteConfiguration) -> String {
    let mut text = String::from(
        "# WhisperCMS site configuration. It is versioned with the site, and every instance of \
         the site\n# reads it. Reference: docs/configuration.md\n",
    );
    setting(&mut text, SITE_SCHEMA, "schema", &site.schema().to_string());
    text.push_str("\n[site]");
    setting(
        &mut text,
        SITE_SCHEMA,
        "site.title",
        &quote(site.title().as_str()),
    );
    let description = site.description().map_or_else(
        || "# description = \"Notes on examples\"".to_owned(),
        |d| format!("description = {}", quote(d.as_str())),
    );
    comment(&mut text, SITE_SCHEMA, "site.description");
    text.push_str(&description);
    text.push('\n');
    setting(
        &mut text,
        SITE_SCHEMA,
        "site.base_address",
        &quote(site.base_address().as_str()),
    );
    setting(
        &mut text,
        SITE_SCHEMA,
        "site.time_zone",
        &quote(site.time_zone().as_str()),
    );
    comment(&mut text, SITE_SCHEMA, "environments");
    text.push_str("[environments]\n");
    for (name, branch) in site.environments().iter() {
        let _ = writeln!(text, "{name} = {}", quote(branch.as_str()));
    }
    text.push_str("# staging = \"staging\"\n");
    text
}

/// The local instance settings file for `settings`.
#[must_use]
pub fn render_settings(settings: &InstanceSettings) -> String {
    let mut text = String::from(
        "# WhisperCMS local instance settings for this machine. Do not commit this file.\n\
         # Reference: docs/configuration.md\n",
    );
    setting(&mut text, SETTINGS_SCHEMA, "schema", "1");
    setting(
        &mut text,
        SETTINGS_SCHEMA,
        "site_directory",
        &quote(&settings.site_directory().path().to_string_lossy()),
    );
    comment(&mut text, SETTINGS_SCHEMA, "repository");
    let repository = settings.repository().map_or_else(
        || "# repository = \"https://git.example.com/site.git\"".to_owned(),
        |source| {
            let value = match source {
                RepositorySource::Local(path) => path.to_string_lossy().into_owned(),
                RepositorySource::Remote(address) => address.as_str().to_owned(),
            };
            format!("repository = {}", quote(&value))
        },
    );
    text.push_str(&repository);
    text.push('\n');
    text
}

/// Appends a blank line, the comment for `name`, and `key = value`.
fn setting(text: &mut String, schema: &[Field], name: &str, value: &str) {
    comment(text, schema, name);
    let key = name.rsplit('.').next().unwrap_or(name);
    let _ = writeln!(text, "{key} = {value}");
}

/// Appends a blank line and the summary of `name` in `schema` as a comment.
fn comment(text: &mut String, schema: &[Field], name: &str) {
    let summary = schema
        .iter()
        .find(|field| field.name == name)
        .map_or("", |field| field.summary);
    let _ = write!(text, "\n# {summary}\n");
}

/// `value` as a TOML basic string.
fn quote(value: &str) -> String {
    toml::Value::String(value.to_owned()).to_string()
}

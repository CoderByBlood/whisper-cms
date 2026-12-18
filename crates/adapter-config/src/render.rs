//! New configuration files, with a comment explaining every setting.

use std::fmt::Write as _;

use application::configuration::{Field, SETTINGS_SCHEMA, SITE_SCHEMA};
use application::policy::Identities;
use domain::configuration::{
    InstanceSettings, KeySourceSettings, RepositorySource, SiteConfiguration,
};
use domain::policy::{
    ExtensionSelector, Grant, IdentityName, POLICY_SCHEMA, PathPattern, Role, RoleName, SignerRule,
};

/// The starter site configuration for `site`: every setting with a comment saying what it is,
/// and commented-out examples of a description, a default category, a second environment, and a
/// taxonomy, when `site` has none of its own.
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
    let default_category = site.taxonomies().default_category().map_or_else(
        || "# default_category = \"uncategorized\"".to_owned(),
        |path| format!("default_category = {}", quote(path.as_str())),
    );
    comment(&mut text, SITE_SCHEMA, "site.default_category");
    text.push_str(&default_category);
    text.push('\n');
    comment(&mut text, SITE_SCHEMA, "environments");
    text.push_str("[environments]\n");
    for (name, branch) in site.environments().iter() {
        let _ = writeln!(text, "{name} = {}", quote(branch.as_str()));
    }
    text.push_str("# staging = \"staging\"\n");
    comment(&mut text, SITE_SCHEMA, "taxonomies");
    let mut declared = site.taxonomies().declared().peekable();
    if declared.peek().is_none() {
        text.push_str(
            "# [taxonomies.series]\n# name = \"Series\"\n# hierarchical = true\n# kinds = [\"posts\"]\n",
        );
    }
    for taxonomy in declared {
        let kinds: Vec<String> = taxonomy
            .kinds()
            .iter()
            .map(|kind| quote(kind.folder()))
            .collect();
        let _ = writeln!(
            text,
            "[taxonomies.{}]\nname = {}\nhierarchical = {}\nkinds = [{}]",
            taxonomy.slug(),
            quote(taxonomy.name().as_str()),
            taxonomy.hierarchical(),
            kinds.join(", ")
        );
    }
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
    if let Some(path) = settings.repository_certificate() {
        let path = quote(&path.to_string_lossy());
        setting(&mut text, SETTINGS_SCHEMA, "repository_certificate", &path);
    } else {
        comment(&mut text, SETTINGS_SCHEMA, "repository_certificate");
        text.push_str("# repository_certificate = \"/etc/ssl/git-authority.pem\"\n");
    }
    if let Some(commit) = settings.trusted_commit() {
        let commit = quote(&commit.to_string());
        setting(&mut text, SETTINGS_SCHEMA, "trusted_commit", &commit);
    } else {
        comment(&mut text, SETTINGS_SCHEMA, "trusted_commit");
        text.push_str("# trusted_commit = \"0123456789abcdef0123456789abcdef01234567\"\n");
    }
    text.push_str("\n[secrets]\n");
    let (key, file) = match settings.secrets() {
        KeySourceSettings::Platform => ("platform", None),
        KeySourceSettings::File(path) => ("file", Some(path)),
        KeySourceSettings::Environment => ("environment", None),
    };
    setting(&mut text, SETTINGS_SCHEMA, "secrets.key", &quote(key));
    if let Some(path) = file {
        let path = quote(&path.to_string_lossy());
        setting(&mut text, SETTINGS_SCHEMA, "secrets.key_file", &path);
    } else {
        comment(&mut text, SETTINGS_SCHEMA, "secrets.key_file");
        text.push_str("# key_file = \"/run/secrets/whisper.key\"\n");
    }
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

/// A policy file of `kind = "roles"` defining `roles`, each with its description as a comment.
#[must_use]
pub fn render_roles(roles: &[Role]) -> String {
    let mut text = format!(
        "# WhisperCMS roles. A role allows actions, and may include the grants of other roles.\n\
         # Only what a role grants is allowed. Reference: docs/policy.md\n\
         schema = {POLICY_SCHEMA}\nkind = \"roles\"\n"
    );
    for role in roles {
        let comment = role
            .description()
            .map_or_else(String::new, |d| format!("# {}\n", d.as_str()));
        let _ = write!(text, "\n{comment}[roles.{}]\n", key(role.name().as_str()));
        if let Some(description) = role.description() {
            let _ = writeln!(text, "description = {}", quote(description.as_str()));
        }
        let _ = writeln!(
            text,
            "includes = {}",
            list(role.includes().iter().map(RoleName::as_str))
        );
        text.push_str("grants = [\n");
        for grant in role.grants() {
            let _ = writeln!(text, "  {},", grant_table(grant));
        }
        text.push_str("]\n");
    }
    text
}

/// A policy file of `kind = "identities"` holding `identities`.
#[must_use]
pub fn render_identities(identities: &Identities) -> String {
    let mut text = format!(
        "# WhisperCMS identities and the roles they hold. Every privileged action is attributed\n\
         # to one of them. Reference: docs/policy.md\n\
         schema = {POLICY_SCHEMA}\nkind = \"identities\"\n\n\
         # Admins: the people who administer and write the site. `disabled = true` denies an\n\
         # admin everything. `keys` lists the SSH public keys an admin signs commits with, such as\n\
         # keys = [\"ssh-ed25519 AAAA...\"]\n"
    );
    for admin in &identities.admins {
        let _ = write!(
            text,
            "[admins.{}]\nname = {}\nroles = {}\n",
            key(admin.name().as_str()),
            quote(admin.display().as_str()),
            list(admin.roles().iter().map(RoleName::as_str))
        );
        if admin.disabled() {
            text.push_str("disabled = true\n");
        }
        if !admin.keys().is_empty() {
            text.push_str("keys = [\n");
            for key in admin.keys() {
                let _ = writeln!(text, "  {},", quote(&key.to_string()));
            }
            text.push_str("]\n");
        }
        text.push('\n');
    }
    text.push_str("# System identities: parts of WhisperCMS itself.\n");
    for (system, roles) in &identities.systems {
        let _ = write!(
            text,
            "[systems.{}]\nroles = {}\n\n",
            key(system.as_str()),
            list(roles.iter().map(RoleName::as_str))
        );
    }
    text.push_str(
        "# Extensions, by `publisher/name`, or \"*\" for every extension. Extensions may only ever\n\
         # submit change proposals.\n",
    );
    for (selector, roles) in &identities.extensions {
        let name = match selector {
            ExtensionSelector::All => "*".to_owned(),
            ExtensionSelector::One(id) => id.to_string(),
        };
        let _ = write!(
            text,
            "[extensions.{}]\nroles = {}\n\n",
            key(&name),
            list(roles.iter().map(RoleName::as_str))
        );
    }
    text.truncate(text.trim_end().len());
    text.push('\n');
    text
}

/// A policy file of `kind = "signers"` holding `rules`.
#[must_use]
pub fn render_signers(rules: &[SignerRule]) -> String {
    let mut text = format!(
        "# WhisperCMS signers: who may change which paths of this repository. Every commit must be\n\
         # signed with a key of an admin these rules allow. Reference: docs/policy.md\n\
         schema = {POLICY_SCHEMA}\nkind = \"signers\"\n"
    );
    for rule in rules {
        let _ = write!(
            text,
            "\n[[rules]]\npaths = {}\nroles = {}\nadmins = {}\n",
            list(rule.paths().iter().map(PathPattern::as_str)),
            list(rule.roles().iter().map(RoleName::as_str)),
            list(rule.admins().iter().map(IdentityName::as_str))
        );
    }
    text
}

/// `grant` as an inline table, with only the limits it has.
fn grant_table(grant: &Grant) -> String {
    let condition = grant.condition();
    let mut fields = vec![format!("action = {}", quote(grant.action().as_str()))];
    if condition.own {
        fields.push("own = true".to_owned());
    }
    if !condition.kinds.is_empty() {
        fields.push(format!(
            "kinds = {}",
            list(condition.kinds.iter().map(|k| k.as_str()))
        ));
    }
    if !condition.statuses.is_empty() {
        fields.push(format!(
            "statuses = {}",
            list(condition.statuses.iter().map(|s| s.as_str()))
        ));
    }
    format!("{{ {} }}", fields.join(", "))
}

/// `values` as a TOML array of strings.
fn list<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = values.map(quote).collect();
    format!("[{}]", quoted.join(", "))
}

/// `name` as a TOML key: bare when it may be, else quoted.
fn key(name: &str) -> String {
    if name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        name.to_owned()
    } else {
        quote(name)
    }
}

//! The project of a plugin or a theme: the language it is written in, its settings, and the manifest
//! that is made from them and its compiled module (specs/024-extension-sdk/data-model.md, research
//! R10; specs/025-theme-runtime research R15).

use std::collections::BTreeSet;
use std::fmt;

use super::{
    Capability, EventName, ExtensionKind, ExtensionVersion, HomePage, HostInterface,
    HostRequirement, Manifest, ModuleShape, Need, ShownText,
};
use crate::configuration::InvalidValue;
use crate::policy::ExtensionId;
use crate::theme::Routes;

/// The language of a plugin project, which decides how it is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Language {
    /// Rust, built with Cargo: the project has a `Cargo.toml`.
    Rust,
    /// `AssemblyScript`, built with its compiler on Node.js: the project has a `package.json`.
    AssemblyScript,
}

impl Language {
    /// Every language there is.
    pub const ALL: [Self; 2] = [Self::Rust, Self::AssemblyScript];

    /// The name, as `whisper extension new --language` takes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::AssemblyScript => "assemblyscript",
        }
    }

    /// The file of a project in the language that has its settings, in the project's folder.
    #[must_use]
    pub const fn settings_file(self) -> &'static str {
        match self {
            Self::Rust => "Cargo.toml",
            Self::AssemblyScript => "package.json",
        }
    }

    /// The language called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.as_str() == name)
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A setting of a project, which gives a field of the manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Setting {
    /// The extension's publisher and name.
    Id,
    /// Its version.
    Version,
    /// Its name for people.
    Name,
    /// What it does.
    Description,
    /// Its licence.
    License,
    /// Where to read more.
    Homepage,
    /// The capabilities that it can do without.
    Optional,
}

impl Setting {
    /// Every setting, in the order of the manifest's fields.
    pub const ALL: [Self; 7] = [
        Self::Id,
        Self::Version,
        Self::Name,
        Self::Description,
        Self::License,
        Self::Homepage,
        Self::Optional,
    ];

    /// The field of the manifest that it gives.
    #[must_use]
    pub const fn manifest_field(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Version => "version",
            Self::Name => "name",
            Self::Description => "description",
            Self::License => "license",
            Self::Homepage => "homepage",
            Self::Optional => "capabilities",
        }
    }

    /// Where a project in `language` has it: a key of `Cargo.toml` or of `package.json`.
    #[must_use]
    pub const fn source(self, language: Language) -> &'static str {
        match (language, self) {
            (Language::Rust, Self::Id) => "package.metadata.whispercms.id",
            (Language::Rust, Self::Version) => "package.version",
            (Language::Rust, Self::Name) => "package.metadata.whispercms.name",
            (Language::Rust, Self::Description) => "package.description",
            (Language::Rust, Self::License) => "package.license",
            (Language::Rust, Self::Homepage) => "package.homepage",
            (Language::Rust, Self::Optional) => "package.metadata.whispercms.optional",
            (Language::AssemblyScript, Self::Id) => "whispercms.id",
            (Language::AssemblyScript, Self::Version) => "version",
            (Language::AssemblyScript, Self::Name) => "whispercms.name",
            (Language::AssemblyScript, Self::Description) => "description",
            (Language::AssemblyScript, Self::License) => "license",
            (Language::AssemblyScript, Self::Homepage) => "homepage",
            (Language::AssemblyScript, Self::Optional) => "whispercms.optional",
        }
    }
}

/// The settings of a project as its files have them, before they are checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawSettings {
    /// The extension's publisher and name, `publisher/name`.
    pub id: Option<String>,
    /// Its version.
    pub version: Option<String>,
    /// Its name for people.
    pub name: Option<String>,
    /// What it does.
    pub description: Option<String>,
    /// Its licence.
    pub license: Option<String>,
    /// Where to read more.
    pub homepage: Option<String>,
    /// The names of the capabilities that it can do without.
    pub optional: Vec<String>,
}

/// What is wrong with a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsError {
    /// A setting that every project needs is not there.
    Missing,
    /// The value is not one that the manifest accepts.
    Invalid(InvalidValue),
    /// A name that is no capability of this version.
    UnknownCapability {
        /// The name.
        name: String,
    },
    /// A capability is called optional, and the module does not use it.
    NotUsed {
        /// The capability.
        capability: Capability,
    },
}

/// A setting of a project that cannot be in the manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsProblem {
    /// The setting.
    pub setting: Setting,
    /// The language of the project, which says where the setting is.
    pub language: Language,
    /// What is wrong.
    pub error: SettingsError,
}

impl SettingsProblem {
    /// The field of the manifest that the setting gives.
    #[must_use]
    pub const fn field(&self) -> &'static str {
        self.setting.manifest_field()
    }

    /// Where the project has the setting.
    #[must_use]
    pub const fn source(&self) -> &'static str {
        self.setting.source(self.language)
    }

    /// The code of the problem, as the check of manifests gives it.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match &self.error {
            SettingsError::Missing => "missing-setting",
            SettingsError::Invalid(InvalidValue::Credentials) => "credential-in-address",
            SettingsError::UnknownCapability { .. } => "unknown-capability",
            SettingsError::Invalid(_) | SettingsError::NotUsed { .. } => "invalid-value",
        }
    }
}

impl fmt::Display for SettingsProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let source = self.source();
        match &self.error {
            SettingsError::Missing => write!(
                f,
                "`{source}` is required: it gives the manifest's `{}`",
                self.field()
            ),
            SettingsError::Invalid(error) => write!(f, "`{source}` {error}"),
            SettingsError::UnknownCapability { name } => {
                let all: Vec<String> = Capability::ALL
                    .iter()
                    .map(|one| format!("`{one}`"))
                    .collect();
                write!(
                    f,
                    "`{source}` names `{name}`, which is not a capability of this version of \
                     WhisperCMS; it has {}",
                    all.join(", ")
                )
            }
            SettingsError::NotUsed { capability } => write!(
                f,
                "`{source}` names `{capability}`, which the module does not use; delete it"
            ),
        }
    }
}

/// The checked settings of a plugin project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSettings {
    language: Language,
    /// The manifest without what the module decides: its kind, host interface, events, routes, and
    /// requests.
    manifest: Manifest,
    optional: BTreeSet<Capability>,
}

impl ProjectSettings {
    /// Checks the settings `raw` of a project in `language` as the check of manifests checks them.
    ///
    /// # Errors
    ///
    /// Every [`SettingsProblem`], in the order of [`Setting::ALL`].
    pub fn new(language: Language, raw: &RawSettings) -> Result<Self, Vec<SettingsProblem>> {
        let mut problems = Vec::new();
        let mut report = |setting, error| {
            problems.push(SettingsProblem {
                setting,
                language,
                error,
            });
        };
        let mut required = |setting, text: &Option<String>| {
            if text.is_none() {
                report(setting, SettingsError::Missing);
            }
            text.clone()
        };
        let (id, version) = (
            required(Setting::Id, &raw.id),
            required(Setting::Version, &raw.version),
        );
        let id = id.map(|text| ExtensionId::parse(&text));
        let version = version.map(|text| ExtensionVersion::parse(&text));
        let shown =
            |text: &Option<String>, max| text.as_deref().map(|text| ShownText::new(text, max));
        let name = shown(&raw.name, ShownText::NAME);
        let description = shown(&raw.description, ShownText::DESCRIPTION);
        let license = shown(&raw.license, ShownText::LICENSE);
        let homepage = raw.homepage.as_deref().map(HomePage::parse);
        // The manifest also checks that the identity can name a folder.
        let placed = id.map(|id| {
            id.and_then(|id| {
                Manifest::new(
                    id,
                    ExtensionVersion::UNSET,
                    ExtensionKind::Plugin,
                    HostRequirement::ANY,
                )
            })
        });
        let mut checked = Checked::default();
        let manifest = checked.take(Setting::Id, placed);
        let version = checked.take(Setting::Version, version);
        let name = checked.take(Setting::Name, name);
        let description = checked.take(Setting::Description, description);
        let license = checked.take(Setting::License, license);
        let homepage = checked.take(Setting::Homepage, homepage);
        let mut optional = BTreeSet::new();
        for name in &raw.optional {
            match Capability::named(name) {
                Some(capability) => {
                    optional.insert(capability);
                }
                None => checked.errors.push((
                    Setting::Optional,
                    SettingsError::UnknownCapability { name: name.clone() },
                )),
            }
        }
        for (setting, error) in checked.errors {
            report(setting, error);
        }
        problems.sort_by_key(|problem| problem.setting);
        match (manifest, version) {
            (Some(mut manifest), Some(version)) if problems.is_empty() => {
                manifest.version = version;
                manifest.name = name;
                manifest.description = description;
                manifest.license = license;
                manifest.homepage = homepage;
                Ok(Self {
                    language,
                    manifest,
                    optional,
                })
            }
            _ => Err(problems),
        }
    }

    /// The language of the project.
    #[must_use]
    pub const fn language(&self) -> Language {
        self.language
    }

    /// The extension's publisher and name.
    #[must_use]
    pub const fn id(&self) -> &ExtensionId {
        self.manifest.id()
    }

    /// Its version.
    #[must_use]
    pub const fn version(&self) -> &ExtensionVersion {
        &self.manifest.version
    }

    /// Its name for people.
    #[must_use]
    pub const fn name(&self) -> Option<&ShownText> {
        self.manifest.name.as_ref()
    }

    /// What it does.
    #[must_use]
    pub const fn description(&self) -> Option<&ShownText> {
        self.manifest.description.as_ref()
    }

    /// Its licence.
    #[must_use]
    pub const fn license(&self) -> Option<&ShownText> {
        self.manifest.license.as_ref()
    }

    /// Where to read more.
    #[must_use]
    pub const fn homepage(&self) -> Option<&HomePage> {
        self.manifest.homepage.as_ref()
    }

    /// The capabilities that it can do without.
    #[must_use]
    pub const fn optional(&self) -> &BTreeSet<Capability> {
        &self.optional
    }
}

/// The values that were checked, and the errors of those that were not valid.
#[derive(Default)]
struct Checked {
    errors: Vec<(Setting, SettingsError)>,
}

impl Checked {
    /// The value of `setting`, if it is there and valid.
    fn take<T>(&mut self, setting: Setting, value: Option<Result<T, InvalidValue>>) -> Option<T> {
        match value? {
            Ok(value) => Some(value),
            Err(error) => {
                self.errors.push((setting, SettingsError::Invalid(error)));
                None
            }
        }
    }
}

/// What compiling a project gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    /// The module.
    pub module: Vec<u8>,
    /// The events that it has a handler for: those of a plugin.
    pub handled: BTreeSet<EventName>,
    /// The routes that it answers, each by its position; only a theme has them.
    pub routes: Option<Routes>,
    /// The versions of the host interface that its SDK works with.
    pub host_interface: HostRequirement,
}

impl Built {
    /// What was built: a theme if it has routes, and otherwise a plugin.
    #[must_use]
    pub const fn kind(&self) -> ExtensionKind {
        if self.routes.is_some() {
            ExtensionKind::Theme
        } else {
            ExtensionKind::Plugin
        }
    }
}

/// The manifest of the extension with `settings`, which was `built` into a module of `shape`
/// (research R10): it requests the capability of each function that the module imports, and
/// `observe-requests` when a handled event needs it; those of [`ProjectSettings::optional`] as
/// optional, the others as required.
///
/// # Errors
///
/// A [`SettingsError::NotUsed`] for each optional capability that the module does not use.
pub fn compose(
    settings: &ProjectSettings,
    built: &Built,
    shape: &ModuleShape,
) -> Result<Manifest, Vec<SettingsProblem>> {
    let imported = shape.imports.iter().filter_map(|import| {
        HostInterface::FUNCTIONS
            .iter()
            .find(|function| {
                (function.module, function.name) == (import.module.as_str(), import.name.as_str())
            })
            .and_then(|function| function.capability)
    });
    let needed = built.handled.iter().filter_map(|event| event.needs());
    let used: BTreeSet<Capability> = imported.chain(needed).collect();
    let problems: Vec<_> = settings
        .optional
        .difference(&used)
        .map(|capability| SettingsProblem {
            setting: Setting::Optional,
            language: settings.language,
            error: SettingsError::NotUsed {
                capability: *capability,
            },
        })
        .collect();
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut manifest = settings.manifest.clone();
    manifest.host.clone_from(&built.host_interface);
    manifest.kind = built.kind();
    manifest.events.clone_from(&built.handled);
    manifest.routes.clone_from(&built.routes);
    manifest.capabilities = used
        .into_iter()
        .map(|capability| {
            let need = if settings.optional.contains(&capability) {
                Need::Optional
            } else {
                Need::Required
            };
            (capability, need)
        })
        .collect();
    Ok(manifest)
}

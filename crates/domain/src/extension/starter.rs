//! What `whisper extension new` writes: the project of a plugin or a theme that builds, tests, and
//! runs unchanged (specs/024-extension-sdk data-model.md `StarterSpec` and `StarterFile`, research
//! R15; specs/025-theme-runtime FR-027).

use crate::extension::ExtensionKind;
use crate::extension::project::Language;
use crate::policy::ExtensionId;

/// The repository of WhisperCMS, where the SDKs are.
pub const REPOSITORY: &str = "https://github.com/CoderByBlood/whisper-cms";

/// Where a new project gets the SDK from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SdkSource {
    /// The repository at a tag or a commit.
    Git {
        /// The tag, such as `v0.1.0`, or a commit.
        tag: String,
    },
    /// A checkout of the repository, at this path.
    Path(String),
}

impl SdkSource {
    /// Whether the Git reference is a commit, which Cargo takes as `rev`: 7 to 40 hexadecimal
    /// digits.
    fn is_commit(reference: &str) -> bool {
        (7..=40).contains(&reference.len())
            && reference.bytes().all(|byte| byte.is_ascii_hexdigit())
    }

    /// The dependency of a `Cargo.toml` on the crate in `folder` of the repository, as an inline
    /// table.
    ///
    /// ```
    /// # use domain::extension::starter::SdkSource;
    /// let tag = SdkSource::Git { tag: "v0.1.0".to_owned() };
    /// assert_eq!(
    ///     tag.cargo("crates/sdk"),
    ///     r#"{ git = "https://github.com/CoderByBlood/whisper-cms", tag = "v0.1.0" }"#
    /// );
    /// let commit = SdkSource::Git { tag: "91201c8".to_owned() };
    /// assert!(commit.cargo("crates/sdk").ends_with(r#"rev = "91201c8" }"#));
    /// let path = SdkSource::Path(r#"C:\work\"whisper""#.to_owned());
    /// assert_eq!(path.cargo("crates/sdk"), r#"{ path = "C:\\work\\\"whisper\"/crates/sdk" }"#);
    /// ```
    #[must_use]
    pub fn cargo(&self, folder: &str) -> String {
        match self {
            Self::Git { tag } => {
                let key = if Self::is_commit(tag) { "rev" } else { "tag" };
                format!(
                    "{{ git = {}, {key} = {} }}",
                    quoted(REPOSITORY),
                    quoted(tag)
                )
            }
            Self::Path(path) => format!("{{ path = {} }}", quoted(&format!("{path}/{folder}"))),
        }
    }

    /// The version of the `AssemblyScript` SDK in a `package.json`, as a JSON string: npm installs
    /// it from the root of the repository (research R16).
    ///
    /// ```
    /// # use domain::extension::starter::SdkSource;
    /// let tag = SdkSource::Git { tag: "v0.1.0".to_owned() };
    /// assert_eq!(tag.npm(), r#""git+https://github.com/CoderByBlood/whisper-cms.git#v0.1.0""#);
    /// assert_eq!(SdkSource::Path("/src/whisper".to_owned()).npm(), r#""file:/src/whisper""#);
    /// ```
    #[must_use]
    pub fn npm(&self) -> String {
        match self {
            Self::Git { tag } => quoted(&format!("git+{REPOSITORY}.git#{tag}")),
            Self::Path(path) => quoted(&format!("file:{path}")),
        }
    }
}

/// `text` as a string of both TOML and JSON, which escape alike.
pub(crate) fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            control if control.is_control() => {
                quoted.extend(format!("\\u{:04X}", u32::from(control)).chars());
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// The name people see of the new extension `id`: the identity's name, capitalised.
#[must_use]
pub fn display_name(id: &ExtensionId) -> String {
    let mut characters = id.name().as_str().chars();
    // A name is never empty.
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// What a new project is: its kind, language, identity, and SDK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StarterSpec {
    /// Whether it is a plugin or a theme.
    pub kind: ExtensionKind,
    /// The language.
    pub language: Language,
    /// The extension's identity.
    pub id: ExtensionId,
    /// Where the project gets the SDK.
    pub sdk: SdkSource,
    /// Whether a plugin provides media, instead of what a new one does (specs/037-media-references research R14).
    pub media: bool,
}

impl StarterSpec {
    /// The name people see: the identity's name, capitalised.
    ///
    /// ```
    /// # use domain::extension::ExtensionKind;
    /// # use domain::extension::project::Language;
    /// # use domain::extension::starter::{SdkSource, StarterSpec};
    /// # use domain::policy::ExtensionId;
    /// let spec = StarterSpec {
    ///     kind: ExtensionKind::Plugin,
    ///     language: Language::Rust,
    ///     id: ExtensionId::parse("acme/seo-tools").unwrap(),
    ///     sdk: SdkSource::Path("/src".to_owned()),
    ///     media: false,
    /// };
    /// assert_eq!(spec.display_name(), "Seo-tools");
    /// assert_eq!(spec.package_name(), "acme-seo-tools");
    /// ```
    #[must_use]
    pub fn display_name(&self) -> String {
        display_name(&self.id)
    }

    /// The name of the crate or the package: `<publisher>-<name>`.
    #[must_use]
    pub fn package_name(&self) -> String {
        format!("{}-{}", self.id.publisher(), self.id.name())
    }
}

/// A file of a new project: its path in the project, with `/` between folders, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StarterFile {
    /// Where, in the project.
    pub path: &'static str,
    /// What it says.
    pub text: String,
}

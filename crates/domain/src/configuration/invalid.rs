//! Why a configuration value was rejected.

use std::fmt;

use super::EnvironmentName;
use crate::content::Slug;
use crate::menu::MenuName;
use crate::policy::{
    Action, ExtensionId, IdentityId, IdentityKind, IdentityName, KeyFingerprint, RoleName,
    SigningKey, SystemIdentity,
};

/// The rule a configuration or policy value broke. Messages complete the sentence "the value …" and never
/// contain the rejected value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidValue {
    /// Required text is empty.
    #[error("must not be empty")]
    Empty,
    /// Text is longer than allowed.
    #[error("must be at most {max} characters long, but is {found}")]
    TooLong {
        /// The most characters allowed.
        max: usize,
        /// How many characters it has.
        found: usize,
    },
    /// Text contains a control character that is not allowed.
    #[error("must not contain control characters")]
    ControlCharacter,
    /// Text contains a character that changes the direction of writing, or ends a line unseen.
    #[error("must not contain characters that change the direction of writing")]
    DirectionCharacter,
    /// Text starts or ends with whitespace.
    #[error("must not start or end with whitespace")]
    SurroundingWhitespace,
    /// A path that must be absolute is not.
    #[error("must be an absolute path")]
    NotAbsolute,
    /// Not of the required form.
    #[error("{reason}")]
    Malformed {
        /// The required form, as a sentence ending.
        reason: &'static str,
    },
    /// An address uses a scheme that is not allowed.
    #[error("must use {}", Schemes(allowed))]
    Scheme {
        /// The schemes allowed.
        allowed: &'static [&'static str],
    },
    /// An address contains a password, or an `https` address contains a user name.
    #[error(
        "must not contain a user name or password; credentials are kept out of configuration \
         files"
    )]
    Credentials,
    /// A repository address uses an unencrypted, unauthenticated protocol.
    #[error("must not use `http://` or `git://`, which are unencrypted; use `https://` or SSH")]
    Insecure,
    /// A time zone that is not in the bundled IANA database.
    #[error("is not a time zone in the IANA database")]
    UnknownTimeZone,
    /// More entries than allowed.
    #[error("must have at most {max} entries")]
    TooMany {
        /// The most entries allowed.
        max: usize,
    },
    /// Fewer entries than required.
    #[error("must have at least {min} entry")]
    TooFew {
        /// The fewest entries required.
        min: usize,
    },
    /// Two environments name the same branch.
    #[error("names the same branch as environment `{first}`")]
    DuplicateBranch {
        /// The environment that names the branch again.
        environment: EnvironmentName,
        /// The environment that names it first, in name order.
        first: EnvironmentName,
    },
    /// A schema version this release does not read.
    #[error("{}", Unsupported { found: *found, newest: *newest })]
    Unsupported {
        /// The version found.
        found: i64,
        /// The newest version this release reads.
        newest: u32,
    },
    /// Not an identity identifier.
    #[error("must be `admin:<name>`, `system:<name>`, or `extension:<publisher>/<name>`")]
    NotAnIdentity,
    /// Not an action in the catalogue.
    #[error("is not an action in the catalogue")]
    UnknownAction,
    /// Not one of the system identities.
    #[error("is not a system identity; system identities are {}", SystemNames)]
    UnknownSystemIdentity,
    /// A role that is not defined.
    #[error("names role `{role}`, which is not defined")]
    UnknownRole {
        /// The role named.
        role: RoleName,
    },
    /// A role defined more than once.
    #[error("defines role `{role}` more than once")]
    DuplicateRole {
        /// The role.
        role: RoleName,
    },
    /// An identity defined more than once.
    #[error("defines identity `{identity}` more than once")]
    DuplicateIdentity {
        /// The identity.
        identity: IdentityId,
    },
    /// Roles that include each other.
    #[error("makes roles include each other: {}", Cycle(roles))]
    RoleCycle {
        /// The roles of the cycle, in include order, starting with the first in name order.
        roles: Vec<RoleName>,
    },
    /// A role given to a kind of identity that may never be allowed one of its actions.
    #[error(
        "gives role `{role}`, which grants `{action}`, to {kind} identities; only {} identities \
         may ever be allowed `{action}`",
        Kinds(action.allowed_kinds())
    )]
    ForbiddenGrant {
        /// The role given.
        role: RoleName,
        /// The action it grants, directly or through an included role.
        action: Action,
        /// The kind of identity it is given to.
        kind: IdentityKind,
    },
    /// A condition on an action that acts on the whole site.
    #[error(
        "limits a site action with `own`, `kinds`, or `statuses`, which apply only to item \
         actions"
    )]
    ConditionOnSiteAction,
    /// A role grants an action on paths, which only a signers file can.
    #[error("grants an action on paths of the repository, which a role cannot grant")]
    PathActionInRole,
    /// A public key of a type that is not accepted.
    #[error("must be an SSH public key of type {}", KeyKinds)]
    UnsupportedKey,
    /// Not a public key, though it claims an accepted type.
    #[error("must be one whole public key, as the line of a `.pub` file")]
    InvalidKey,
    /// Two admins hold the same key, so a signature would not name one person.
    #[error("gives admins `{first}` and `{second}` the same key, {key}")]
    DuplicateKey {
        /// The key.
        key: KeyFingerprint,
        /// The admin who holds it first.
        first: IdentityName,
        /// The other admin who holds it.
        second: IdentityName,
    },
    /// Not a pattern of repository paths.
    #[error("{reason}")]
    InvalidPattern {
        /// The rule broken, as a sentence ending.
        reason: &'static str,
    },
    /// A signer rule that allows nobody.
    #[error("must name at least one role or admin")]
    NoSigners,
    /// An admin that is not defined.
    #[error("names admin `{admin}`, who is not defined")]
    UnknownAdmin {
        /// The admin named.
        admin: IdentityName,
    },
    /// A secret's value is empty or larger than 64 KiB.
    #[error("must be between 1 byte and 64 KiB long")]
    SecretValueSize,
    /// A protection key that is not 64 hexadecimal characters.
    #[error("must be 64 hexadecimal characters")]
    ProtectionKeyText,
    /// Not a Git object id.
    #[error("must be 40 lowercase hexadecimal characters")]
    ObjectId,
    /// Not a plain relative path inside a repository.
    #[error("must be a plain relative path inside the repository: {reason}")]
    RepositoryPath {
        /// The rule broken, as a sentence ending.
        reason: &'static str,
    },
    /// Not the name of a file that every platform can hold.
    #[error("{reason}")]
    PackagePath {
        /// The rule broken, as a sentence ending.
        reason: &'static str,
    },
    /// A publisher is defined twice.
    #[error("defines the publisher `{publisher}`, who is defined already")]
    DuplicatePublisher {
        /// The publisher.
        publisher: IdentityName,
    },
    /// An extension is granted capabilities in two places.
    #[error("grants capabilities to `{extension}`, which has grants already")]
    DuplicateGrants {
        /// The extension.
        extension: ExtensionId,
    },
    /// Two publishers have the same key, so a signature would not name one of them.
    #[error("has the key {key}, which the publisher `{first}` has already")]
    KeyOfTwoPublishers {
        /// The key.
        key: KeyFingerprint,
        /// The publisher who has it already.
        first: IdentityName,
    },
    /// Not a slug; the closest valid slug, if there is one.
    #[error("must be lowercase letters and digits, with single hyphens between them")]
    Slug {
        /// The closest valid slug.
        suggestion: Option<Slug>,
    },
    /// Not a status of content.
    #[error("must be `draft`, `published`, `scheduled`, or `private`")]
    Status,
    /// Not a date, or one outside the supported years.
    #[error("must be a date and time such as 2026-12-17T08:30:00Z")]
    Date,
    /// A date that a file holds in another form than UTC.
    #[error("must be a date and time in UTC, such as 2026-12-17T08:30:00Z")]
    NotUtc,
    /// A local time the site's time zone skips.
    #[error(
        "does not exist in the site's time zone, whose clocks skip it; give an offset such as \
         +01:00"
    )]
    NoSuchLocalTime,
    /// A local time the site's time zone repeats.
    #[error(
        "happens twice in the site's time zone, whose clocks go back; give an offset such as \
         +01:00"
    )]
    AmbiguousLocalTime,
    /// A last update before the publication date.
    #[error("must not be before `date`")]
    UpdatedBeforeDate,
    /// A last update without a publication date.
    #[error("needs a `date` as well")]
    UpdatedWithoutDate,
    /// An item without the date its status needs: a scheduled item, or a published or private
    /// post.
    #[error("is required when `status` is `{status}`")]
    StatusNeedsDate {
        /// The status's name.
        status: &'static str,
    },
    /// Not a reference to a medium.
    #[error(
        "must be a path inside the `media/` folder, such as `2026/photo.jpg`, a medium of a library, such as \
         `library:photos/2026/photo.jpg`, or an `https://` address"
    )]
    Media,
    /// What begins with `library:` and names no medium (specs/037-media-references research R1).
    #[error(
        "must be `library:`, the name that `site.toml` gives a source, `/`, and the name of the medium with the \
         service, such as `library:photos/2026/photo.jpg`"
    )]
    LibraryMedium,
    /// A key that no medium written as a table has.
    #[error("can only have `file`, `alt`, `decorative`, `caption`, `name`, `width`, and `height`")]
    MediumKeys,
    /// A key of a medium that is written as a table.
    #[error("has a key `{key}` that {problem}")]
    MediumKey {
        /// The key.
        key: &'static str,
        /// What is wrong with its value.
        problem: Box<InvalidValue>,
    },
    /// A declared taxonomy named after a built-in taxonomy or a front-matter field.
    #[error("is the name of a built-in taxonomy or of a front-matter field")]
    ReservedTaxonomy {
        /// The slug declared.
        slug: String,
    },
    /// Not a kind of content.
    #[error("must be `posts`, `pages`, or a declared type")]
    UnknownKind,
    /// Not a path of robots.txt (specs/038-sitemaps-discovery).
    #[error(
        "must have paths that begin with `/` and have at most 500 visible ASCII characters, without `#`, and with `$` \
         only at the end"
    )]
    CrawlerPath,
    /// More rules for crawlers than fit into robots.txt (specs/038-sitemaps-discovery).
    #[error(
        "makes robots.txt longer than 200 KiB: the rules for all crawlers are repeated for each name"
    )]
    CrawlerRulesTooLong,
    /// Not a taxonomy of the site (specs/038-sitemaps-discovery).
    #[error("must be `categories`, `tags`, or a declared taxonomy")]
    UnknownTaxonomy,
    /// A menu that the site does not have (specs/034-navigation-menus contracts/configuration.md).
    #[error("names menu `{menu}`, which does not exist")]
    UnknownMenu {
        /// The menu named.
        menu: MenuName,
    },
    /// A declared content type of a built-in kind, or with a reserved slug.
    #[error("is the folder of a built-in kind or of the term files")]
    ReservedType {
        /// The slug declared.
        slug: String,
    },
    /// Text with characters outside ASCII where only ASCII is allowed.
    #[error("must hold only ASCII letters, digits, and hyphens")]
    NotAscii,
    /// An item given a kind of the other shape: a hierarchical kind for a dated item, or a dated
    /// kind for a hierarchical one.
    #[error("is not a kind of {shape} items")]
    WrongShape {
        /// `dated` or `hierarchical`: the shape the kind should have had.
        shape: &'static str,
    },
    /// A path with more levels than allowed.
    #[error("must have at most {max} levels")]
    TooDeep {
        /// The most levels allowed.
        max: usize,
    },
    /// A list that names one value twice.
    #[error("lists the same value twice")]
    Duplicate,
    /// Not a field name.
    #[error("must be 1–64 lowercase ASCII letters, digits, and `_`, starting with a letter")]
    FieldName,
    /// A number outside the bounds a setting allows.
    #[error("must be from {min} to {max}")]
    OutOfRange {
        /// The least allowed.
        min: u64,
        /// The most allowed.
        max: u64,
    },
    /// A number that is not finite.
    #[error("must be a finite number")]
    NotFinite,
    /// More queryable fields than a type may have.
    #[error("must mark at most {max} fields of a type `queryable`")]
    TooManyQueryable {
        /// The most queryable fields allowed.
        max: usize,
    },
    /// A rule a field's type does not have.
    #[error("`{rule}` is not a rule of {field_type} fields")]
    RuleNotAllowed {
        /// The rule's setting.
        rule: &'static str,
        /// The field's type, or `single-valued` for a count rule on a field without `list`.
        field_type: &'static str,
    },
    /// A rule a field's type needs, missing.
    #[error("{field_type} fields need `{rule}`")]
    RuleMissing {
        /// The rule's setting.
        rule: &'static str,
        /// The field's type.
        field_type: &'static str,
    },
    /// A minimum above its maximum.
    #[error("must not have a minimum above its maximum")]
    MinAboveMax,
    /// A default the field's own rules refuse.
    #[error("has a `default` its own rules refuse: {reason}")]
    DefaultRefused {
        /// Why the rules refuse it.
        reason: String,
    },
    /// A required field with a default.
    #[error("must not have a `default` when it is `required`")]
    RequiredWithDefault,
    /// A field marked searchable whose type holds no words.
    #[error("cannot be `searchable`: {field_type} fields hold no words")]
    NotSearchable {
        /// The field's type.
        field_type: &'static str,
    },
    /// A field marked queryable whose type cannot be queried.
    #[error("cannot be `queryable`: {field_type} fields cannot be searched or sorted")]
    NotQueryable {
        /// The field's type.
        field_type: &'static str,
    },
    /// A permalink structure that cannot name each item (specs/014-permalinks-url-resolution
    /// research R1).
    #[error("{reason}")]
    BadStructure {
        /// What is wrong.
        reason: String,
    },
    /// Two settings giving the same address base.
    #[error("uses the same base as `{first}`")]
    SameBase {
        /// The setting given first.
        first: String,
        /// The setting that repeats it.
        second: String,
    },
    /// A redirect that breaks a rule (specs/015-redirects research R1).
    #[error("{reason}")]
    BadRedirect {
        /// What is wrong.
        reason: String,
    },
    /// Not an address on the site (specs/019-ingress-controller data-model.md `CorsRule.path`).
    #[error("{reason}")]
    BadPath {
        /// What is wrong.
        reason: String,
    },
    /// A redirect to an unencrypted address.
    #[error("must not use `http://`, which is unencrypted; use `https://`")]
    InsecureRedirect,
    /// HTML that a site cannot permit (specs/016-content-rendering research R8).
    #[error("{reason}")]
    BadHtml {
        /// What is wrong.
        reason: String,
    },
    /// No enabled admin may change policy.
    #[error(
        "leaves no enabled admin identity whose roles grant `policy.change`, so no one could \
         ever change policy again"
    )]
    NoAdministrator,
}

/// Formats the system identities as `` `server` ``.
struct SystemNames;

impl fmt::Display for SystemNames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = SystemIdentity::ALL
            .iter()
            .map(|s| format!("`{s}`"))
            .collect();
        f.write_str(&names.join(", "))
    }
}

/// Formats the accepted key types as `` `a`, `b` ``.
struct KeyKinds;

impl fmt::Display for KeyKinds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = SigningKey::KINDS.map(|kind| format!("`{kind}`"));
        f.write_str(&names.join(", "))
    }
}

/// Formats a cycle of roles as `a → b → a`.
struct Cycle<'a>(&'a [RoleName]);

impl fmt::Display for Cycle<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self
            .0
            .iter()
            .chain(self.0.first())
            .map(RoleName::as_str)
            .collect();
        f.write_str(&names.join(" → "))
    }
}

/// Formats identity kinds as `admin` or `admin and system`.
struct Kinds(&'static [IdentityKind]);

impl fmt::Display for Kinds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.0.iter().map(|k| k.as_str()).collect();
        f.write_str(&names.join(" and "))
    }
}

/// Formats a list of schemes as `` `a` or `b` ``.
struct Schemes(&'static [&'static str]);

impl fmt::Display for Schemes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self.0.iter().map(|s| format!("`{s}`")).collect();
        f.write_str(&names.join(" or "))
    }
}

/// Explains an unsupported schema version: newer ones need a newer release, older ones a
/// migration.
struct Unsupported {
    found: i64,
    newest: u32,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { found, newest } = self;
        if *found > i64::from(*newest) {
            write!(
                f,
                "schema {found} needs a newer release of WhisperCMS; this release reads schema \
                 {newest}"
            )
        } else {
            write!(
                f,
                "schema {found} is not supported; migrate the file to schema {newest}"
            )
        }
    }
}

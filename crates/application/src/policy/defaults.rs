//! The default roles and the identities of a new site (research R8, R11).

use std::collections::{BTreeMap, BTreeSet};

use domain::policy::{
    Action, AdminIdentity, Condition, DisplayName, ExtensionSelector, Grant, IdentityName,
    ItemKind, PathPattern, PolicySet, Role, RoleName, SignerRule, SigningKey, Status,
    SystemIdentity,
};

use super::{POLICY_DIRECTORY, SIGNERS_FILE};

/// One grant of a default role: the action, whether only owned items, and the kinds and
/// statuses it is limited to (empty: any).
type GrantSpec = (Action, bool, &'static [ItemKind], &'static [Status]);

/// One default role: name, description, included roles, grants.
type RoleSpec = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [GrantSpec],
);

const POSTS: &[ItemKind] = &[ItemKind::Post];
const MEDIA: &[ItemKind] = &[ItemKind::Media];
const CONTENT: &[ItemKind] = &[ItemKind::Post, ItemKind::Page];
const DRAFTS: &[Status] = &[Status::Draft];
const ANY_KIND: &[ItemKind] = &[];
const ANY_STATUS: &[Status] = &[];

/// The roles of research R8, equivalent to WordPress's.
const DEFAULT_ROLES: &[RoleSpec] = &[
    (
        "contributor",
        "Writes and edits their own draft posts, but cannot publish them.",
        &[],
        &[
            (Action::ContentCreate, true, POSTS, ANY_STATUS),
            (Action::ContentEdit, true, POSTS, DRAFTS),
            (Action::ContentDelete, true, POSTS, DRAFTS),
        ],
    ),
    (
        "author",
        "Writes, publishes, and manages their own posts, and uploads media.",
        &["contributor"],
        &[
            (Action::ContentEdit, true, POSTS, ANY_STATUS),
            (Action::ContentPublish, true, POSTS, ANY_STATUS),
            (Action::ContentUnpublish, true, POSTS, ANY_STATUS),
            (Action::ContentDelete, true, POSTS, ANY_STATUS),
            (Action::MediaUpload, false, ANY_KIND, ANY_STATUS),
            (Action::MediaDelete, true, MEDIA, ANY_STATUS),
        ],
    ),
    (
        "editor",
        "Manages all posts, pages, media, categories, and tags, and decides change proposals.",
        &["author"],
        &[
            (Action::ContentCreate, false, CONTENT, ANY_STATUS),
            (Action::ContentEdit, false, CONTENT, ANY_STATUS),
            (Action::ContentPublish, false, CONTENT, ANY_STATUS),
            (Action::ContentUnpublish, false, CONTENT, ANY_STATUS),
            (Action::ContentDelete, false, CONTENT, ANY_STATUS),
            (Action::MediaDelete, false, ANY_KIND, ANY_STATUS),
            (Action::TaxonomyManage, false, ANY_KIND, ANY_STATUS),
            (Action::ProposalDecide, false, ANY_KIND, ANY_STATUS),
        ],
    ),
    (
        "administrator",
        "Everything an editor may do, and changes configuration, extensions, identities, and \
         policy.",
        &["editor"],
        &[
            (Action::ConfigurationChange, false, ANY_KIND, ANY_STATUS),
            (Action::ExtensionManage, false, ANY_KIND, ANY_STATUS),
            (Action::IdentityManage, false, ANY_KIND, ANY_STATUS),
            (Action::PolicyChange, false, ANY_KIND, ANY_STATUS),
        ],
    ),
    (
        "server",
        "The server: records change proposals and applies approved ones.",
        &[],
        &[
            (Action::ProposalRecord, false, ANY_KIND, ANY_STATUS),
            (Action::ProposalApply, false, ANY_KIND, ANY_STATUS),
        ],
    ),
    (
        "extension",
        "Every extension: may submit change proposals, and nothing else.",
        &[],
        &[(Action::ProposalSubmit, false, ANY_KIND, ANY_STATUS)],
    ),
];

/// The default roles: `contributor`, `author`, `editor`, and `administrator`, equivalent to
/// WordPress's roles of those names, each including the one before; `server`, for the server;
/// and `extension`, for every extension (research R8). `whisper init` writes them.
///
/// ```
/// let names: Vec<String> = application::policy::default_roles()
///     .iter()
///     .map(|role| role.name().to_string())
///     .collect();
/// assert_eq!(names, ["contributor", "author", "editor", "administrator", "server", "extension"]);
/// ```
#[must_use]
pub fn default_roles() -> Vec<Role> {
    DEFAULT_ROLES.iter().filter_map(role).collect()
}

/// The default signer rules: holders of `administrator` may change every path. `whisper init`
/// writes them.
#[must_use]
pub fn default_signers() -> Vec<SignerRule> {
    let source = format!("{POLICY_DIRECTORY}/{SIGNERS_FILE}");
    let everything = PathPattern::parse("*").into_iter().collect();
    SignerRule::new(
        &source,
        0,
        everything,
        names(&["administrator"]),
        BTreeSet::new(),
    )
    .into_iter()
    .collect()
}

/// The role `spec` describes.
fn role(spec: &RoleSpec) -> Option<Role> {
    let (name, description, includes, grants) = *spec;
    RoleName::new(name).ok().map(|name| {
        Role::new(
            name,
            DisplayName::new(description).ok(),
            names(includes),
            grants.iter().filter_map(|(action, own, kinds, statuses)| {
                let condition = Condition {
                    own: *own,
                    kinds: kinds.iter().copied().collect(),
                    statuses: statuses.iter().copied().collect(),
                };
                Grant::new(*action, condition).ok()
            }),
        )
    })
}

/// The role names in `names`.
fn names(names: &[&str]) -> BTreeSet<RoleName> {
    names
        .iter()
        .filter_map(|n| RoleName::new(*n).ok())
        .collect()
}

/// The identities of a policy set, and their roles: what a file of `kind = "identities"` holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identities {
    /// The admins, in name order.
    pub admins: Vec<AdminIdentity>,
    /// The roles of each system identity.
    pub systems: BTreeMap<SystemIdentity, BTreeSet<RoleName>>,
    /// The roles of every extension and of particular extensions.
    pub extensions: BTreeMap<ExtensionSelector, BTreeSet<RoleName>>,
}

impl Identities {
    /// The identities of a new site: the administrator `admin:<name>`, shown as `display`, with
    /// the `administrator` role, signing commits with `keys`; the server with `server`; and every extension with `extension`.
    #[must_use]
    pub fn starter(name: IdentityName, display: DisplayName, keys: Vec<SigningKey>) -> Self {
        Self {
            admins: vec![
                AdminIdentity::new(name, display, names(&["administrator"]), false).with_keys(keys),
            ],
            systems: BTreeMap::from([(SystemIdentity::Server, names(&["server"]))]),
            extensions: BTreeMap::from([(ExtensionSelector::All, names(&["extension"]))]),
        }
    }

    /// The identities of `set`.
    #[must_use]
    pub fn of(set: &PolicySet) -> Self {
        Self {
            admins: set.admins().cloned().collect(),
            systems: set.systems().clone(),
            extensions: set.extensions().clone(),
        }
    }
}

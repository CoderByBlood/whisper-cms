//! The action catalogue, item kinds, and publication statuses (research R8).

use std::fmt;

use super::IdentityKind;

/// What an action acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// One content or media item, which has a kind, an owner, and a status.
    Item,
    /// The site as a whole.
    Site,
    /// One path of the site repository.
    Path,
}

/// Every privileged action, a closed catalogue. Later features add actions; a policy that names
/// an action not in the catalogue is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// `content.create`.
    ContentCreate,
    /// `content.edit`.
    ContentEdit,
    /// `content.publish`.
    ContentPublish,
    /// `content.unpublish`.
    ContentUnpublish,
    /// `content.delete`.
    ContentDelete,
    /// `media.upload`.
    MediaUpload,
    /// `media.delete`.
    MediaDelete,
    /// `taxonomy.manage`.
    TaxonomyManage,
    /// `proposal.decide`.
    ProposalDecide,
    /// `configuration.change`.
    ConfigurationChange,
    /// `extension.manage`.
    ExtensionManage,
    /// `identity.manage`.
    IdentityManage,
    /// `policy.change`.
    PolicyChange,
    /// `repository.change`.
    RepositoryChange,
    /// `proposal.submit`.
    ProposalSubmit,
    /// `proposal.record`.
    ProposalRecord,
    /// `proposal.apply`.
    ProposalApply,
}

/// Admin identities only.
const ADMIN: &[IdentityKind] = &[IdentityKind::Admin];
/// System identities only.
const SYSTEM: &[IdentityKind] = &[IdentityKind::System];
/// Extension identities only.
const EXTENSION: &[IdentityKind] = &[IdentityKind::Extension];

impl Action {
    /// Every action, in catalogue order.
    pub const ALL: [Self; 17] = [
        Self::ContentCreate,
        Self::ContentEdit,
        Self::ContentPublish,
        Self::ContentUnpublish,
        Self::ContentDelete,
        Self::MediaUpload,
        Self::MediaDelete,
        Self::TaxonomyManage,
        Self::ProposalDecide,
        Self::ConfigurationChange,
        Self::ExtensionManage,
        Self::IdentityManage,
        Self::PolicyChange,
        Self::RepositoryChange,
        Self::ProposalSubmit,
        Self::ProposalRecord,
        Self::ProposalApply,
    ];

    /// The action's name, such as `content.publish`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ContentCreate => "content.create",
            Self::ContentEdit => "content.edit",
            Self::ContentPublish => "content.publish",
            Self::ContentUnpublish => "content.unpublish",
            Self::ContentDelete => "content.delete",
            Self::MediaUpload => "media.upload",
            Self::MediaDelete => "media.delete",
            Self::TaxonomyManage => "taxonomy.manage",
            Self::ProposalDecide => "proposal.decide",
            Self::ConfigurationChange => "configuration.change",
            Self::ExtensionManage => "extension.manage",
            Self::IdentityManage => "identity.manage",
            Self::PolicyChange => "policy.change",
            Self::RepositoryChange => "repository.change",
            Self::ProposalSubmit => "proposal.submit",
            Self::ProposalRecord => "proposal.record",
            Self::ProposalApply => "proposal.apply",
        }
    }

    /// The action named `name`, if the catalogue has it.
    ///
    /// ```
    /// # use domain::policy::Action;
    /// assert_eq!(Action::parse("policy.change"), Some(Action::PolicyChange));
    /// assert_eq!(Action::parse("policy.chnage"), None);
    /// ```
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.as_str() == name)
    }

    /// What the action does, in one sentence.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::ContentCreate => "Create a post or page.",
            Self::ContentEdit => "Edit a post or page.",
            Self::ContentPublish => "Publish or schedule a post or page.",
            Self::ContentUnpublish => "Withdraw a published post or page.",
            Self::ContentDelete => "Delete a post or page.",
            Self::MediaUpload => "Upload a media file.",
            Self::MediaDelete => "Delete a media file.",
            Self::TaxonomyManage => "Create, rename, and delete categories and tags.",
            Self::ProposalDecide => "Approve or reject a change proposal.",
            Self::ConfigurationChange => "Change the site configuration.",
            Self::ExtensionManage => "Install, enable, disable, and remove extensions.",
            Self::IdentityManage => "Add, change, and disable identities.",
            Self::PolicyChange => "Change roles and policies.",
            Self::RepositoryChange => "Sign commits that change a path of the site repository.",
            Self::ProposalSubmit => "Submit a change proposal.",
            Self::ProposalRecord => "Record a change proposal in the operational store.",
            Self::ProposalApply => "Apply an approved change proposal to the site repository.",
        }
    }

    /// What the action acts on.
    #[must_use]
    pub const fn scope(self) -> Scope {
        match self {
            Self::ContentCreate
            | Self::ContentEdit
            | Self::ContentPublish
            | Self::ContentUnpublish
            | Self::ContentDelete
            | Self::MediaDelete => Scope::Item,
            Self::RepositoryChange => Scope::Path,
            _ => Scope::Site,
        }
    }

    /// The kinds of identity that may ever be allowed the action, whatever any policy says
    /// (research R5): extensions may only submit proposals (Principle V); only admins decide
    /// proposals and change identities or policy; only system identities record and apply
    /// proposals (Principle X).
    #[must_use]
    pub const fn allowed_kinds(self) -> &'static [IdentityKind] {
        match self {
            Self::ProposalSubmit => EXTENSION,
            Self::ProposalRecord | Self::ProposalApply => SYSTEM,
            _ => ADMIN,
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The kinds of content item. Later features add kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemKind {
    /// A dated entry, such as a blog post.
    Post,
    /// A standalone page.
    Page,
    /// An uploaded media file.
    Media,
}

impl ItemKind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::Post, Self::Page, Self::Media];

    /// The kind's name: `post`, `page`, or `media`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Post => "post",
            Self::Page => "page",
            Self::Media => "media",
        }
    }

    /// The kind named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
}

impl fmt::Display for ItemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The publication status of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// Not published.
    Draft,
    /// To be published at a set time.
    Scheduled,
    /// Public.
    Published,
    /// Published, but visible only to signed-in admins.
    Private,
}

impl Status {
    /// Every status.
    pub const ALL: [Self; 4] = [Self::Draft, Self::Scheduled, Self::Published, Self::Private];

    /// The status's name: `draft`, `scheduled`, `published`, or `private`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Scheduled => "scheduled",
            Self::Published => "published",
            Self::Private => "private",
        }
    }

    /// The status named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == name)
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

//! What an extension may be allowed to use (specs/021-extension-sandbox-host research R6, R7).

use std::collections::BTreeMap;
use std::fmt;

/// The right to use one part of the host interface. They are in the order of their names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    /// To propose scripts from granted addresses. It takes [`Self::ProposeResponses`] too.
    AddScripts,
    /// To call services of others that the grant names, for plugins (specs/028-outbound-network
    /// research R1).
    CallServices,
    /// To send events to other plugins (specs/081-plugin-events FR-020).
    EmitEvents,
    /// To hear what is published, changed, and taken away, for plugins (specs/039-live-content-updates research R13).
    FollowContent,
    /// To decide what the sitemap has, and to forbid crawlers what they may read
    /// (specs/038-sitemaps-discovery research R4, R10).
    GuideCrawlers,
    /// To write lines to the site's log.
    Log,
    /// To receive the events of visitors' requests (specs/022-event-bus-phases research R3).
    ObserveRequests,
    /// To propose changes to answers, for plugins (specs/026-plugin-response-proposals FR-002).
    ProposeResponses,
    /// To ask for published content (specs/025-theme-runtime research R7), for plugins too
    /// (specs/038-sitemaps-discovery research R6).
    ReadContent,
    /// To read the settings that the site gives it (specs/029-extension-configuration FR-015).
    ReadSettings,
    /// To answer at addresses of its own, for plugins (specs/027-plugin-endpoints research R2).
    ServeEndpoints,
    /// To let visitors load media from hosts that the grant names, for plugins (specs/037-media-references
    /// research R6).
    ServeMedia,
    /// To let its endpoints wait for services, for plugins. It takes [`Self::CallServices`] too.
    WaitForServices,
}

impl Capability {
    /// Every capability there is.
    pub const ALL: &'static [Self] = &[
        Self::AddScripts,
        Self::CallServices,
        Self::EmitEvents,
        Self::FollowContent,
        Self::GuideCrawlers,
        Self::Log,
        Self::ObserveRequests,
        Self::ProposeResponses,
        Self::ReadContent,
        Self::ReadSettings,
        Self::ServeEndpoints,
        Self::ServeMedia,
        Self::WaitForServices,
    ];

    /// The name in manifests and in the policy.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Log => "log",
            Self::ObserveRequests => "observe-requests",
            Self::ReadContent => "read-content",
            Self::ReadSettings => "read-settings",
            Self::ProposeResponses => "propose-responses",
            Self::AddScripts => "add-scripts",
            Self::EmitEvents => "emit-events",
            Self::FollowContent => "follow-content",
            Self::GuideCrawlers => "guide-crawlers",
            Self::ServeEndpoints => "serve-endpoints",
            Self::ServeMedia => "serve-media",
            Self::CallServices => "call-services",
            Self::WaitForServices => "wait-for-services",
        }
    }

    /// The capability named `name`.
    ///
    /// ```
    /// use domain::extension::Capability;
    ///
    /// assert_eq!(Capability::named("log"), Some(Capability::Log));
    /// assert_eq!(Capability::named("everything"), None);
    /// ```
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.as_str() == name)
    }

    /// The module that an extension imports this part of the host interface from, if it is one.
    /// `observe-requests` and `follow-content` are none: they decide which events an extension receives. Neither is
    /// `serve-media`, for which no code runs.
    #[must_use]
    pub const fn import_module(self) -> Option<&'static str> {
        match self {
            Self::Log => Some("whispercms:log"),
            Self::FollowContent | Self::ObserveRequests | Self::ServeMedia => None,
            Self::ReadContent => Some("whispercms:content"),
            Self::ReadSettings => Some("whispercms:settings"),
            Self::ProposeResponses => Some("whispercms:response"),
            Self::AddScripts => Some("whispercms:script"),
            Self::EmitEvents => Some("whispercms:plugin-events"),
            Self::GuideCrawlers => Some("whispercms:sitemap"),
            Self::ServeEndpoints => Some("whispercms:endpoint"),
            Self::CallServices => Some("whispercms:services"),
            Self::WaitForServices => Some("whispercms:services-wait"),
        }
    }

    /// What it allows, for the administrator who decides.
    #[must_use]
    pub const fn allows(self) -> &'static str {
        match self {
            Self::Log => "write lines to the site's log",
            Self::ObserveRequests => {
                "receive the method, path, query, and some headers of each visitor request, and what \
                 other plugins tell about requests"
            }
            Self::EmitEvents => {
                "send events to other plugins, which can tell them about visitors' requests"
            }
            Self::FollowContent => {
                "hear which published content appears, changes, or is taken away"
            }
            Self::GuideCrawlers => {
                "add addresses to the sitemap, leave addresses out of it, and tell crawlers what not to \
                 read, which decides what search engines find"
            }
            Self::ReadContent => "read all published content of the site",
            Self::ReadSettings => {
                "read the settings that you give this extension in its folder below `settings/`"
            }
            Self::ProposeResponses => {
                "suggest changes to pages: a status, a redirect, headers, how long pages are kept, \
                 and HTML"
            }
            Self::AddScripts => {
                "add scripts to pages; it, and whoever controls the scripts' addresses, can change \
                 what visitors see and read what they enter on the page"
            }
            Self::ServeEndpoints => {
                "answer at addresses of its own, to which anybody on the internet can send messages"
            }
            Self::ServeMedia => {
                "let visitors load media from the hosts in the grant; each host sees the network \
                 addresses of your visitors"
            }
            Self::CallServices => {
                "send what it knows to the services named in the grant, and get their answers"
            }
            Self::WaitForServices => {
                "let callers of its endpoints wait up to 3 seconds for these services"
            }
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether an extension can do without a capability that it requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Need {
    /// It cannot, and is not loaded without it.
    Required,
    /// It can.
    Optional,
}

impl Need {
    /// The name in manifests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Optional => "optional",
        }
    }

    /// The need named `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [Self::Required, Self::Optional]
            .into_iter()
            .find(|one| one.as_str() == name)
    }
}

/// The capabilities that a manifest requests.
pub type Requests = BTreeMap<Capability, Need>;

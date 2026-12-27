//! The capabilities that a site grants its extensions (specs/021-extension-sandbox-host research R7).

use std::collections::BTreeSet;

use super::ExtensionId;
use crate::configuration::InvalidValue;
use crate::extension::Capability;
use crate::media::MediaHosts;
use crate::proposal::ScriptSources;
use crate::service::ServiceGrants;

/// What a site allows one extension to use. There is none for every extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grants {
    extension: ExtensionId,
    capabilities: BTreeSet<Capability>,
    scripts: ScriptSources,
    services: ServiceGrants,
    media: MediaHosts,
}

impl Grants {
    /// Grants `capabilities` to `extension`, without scripts.
    ///
    /// # Errors
    ///
    /// As [`Self::with_scripts`].
    pub fn new(
        extension: ExtensionId,
        capabilities: Vec<Capability>,
    ) -> Result<Self, InvalidValue> {
        Self::with_scripts(extension, capabilities, ScriptSources::default())
    }

    /// Grants `capabilities` to `extension`, and scripts from `scripts`, without services.
    ///
    /// # Errors
    ///
    /// As [`Self::with_services`].
    pub fn with_scripts(
        extension: ExtensionId,
        capabilities: Vec<Capability>,
        scripts: ScriptSources,
    ) -> Result<Self, InvalidValue> {
        Self::with_services(extension, capabilities, scripts, ServiceGrants::default())
    }

    /// Grants `capabilities` to `extension`, scripts from `scripts`, and calls to `services`, without media.
    ///
    /// # Errors
    ///
    /// As [`Self::with_media`].
    pub fn with_services(
        extension: ExtensionId,
        capabilities: Vec<Capability>,
        scripts: ScriptSources,
        services: ServiceGrants,
    ) -> Result<Self, InvalidValue> {
        let media = MediaHosts::default();
        Self::with_media(extension, capabilities, scripts, services, media)
    }

    /// Grants `capabilities` to `extension`, scripts from `scripts`, calls to `services`, and media from the hosts
    /// `media`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] without a capability, [`InvalidValue::Duplicate`] for one given
    /// twice, and [`InvalidValue::Malformed`] for `add-scripts` without addresses or without
    /// `propose-responses`, and for addresses without `add-scripts`; for
    /// `call-services` without services and the reverse, and for `wait-for-services` without one that
    /// may be waited for and the reverse; and for `serve-media` without hosts and the reverse.
    pub fn with_media(
        extension: ExtensionId,
        capabilities: Vec<Capability>,
        scripts: ScriptSources,
        services: ServiceGrants,
        media: MediaHosts,
    ) -> Result<Self, InvalidValue> {
        let given = capabilities.len();
        let capabilities: BTreeSet<_> = capabilities.into_iter().collect();
        if given == 0 {
            Err(InvalidValue::TooFew { min: 1 })
        } else if capabilities.len() < given {
            Err(InvalidValue::Duplicate)
        } else if capabilities.contains(&Capability::AddScripts) == scripts.is_empty() {
            Err(InvalidValue::Malformed {
                reason: "`add-scripts` and `scripts`, the addresses that scripts may come from, \
                         must be given together",
            })
        } else if !scripts.is_empty() && !capabilities.contains(&Capability::ProposeResponses) {
            Err(InvalidValue::Malformed {
                reason: "`add-scripts` needs `propose-responses` too",
            })
        } else if capabilities.contains(&Capability::CallServices) == services.is_empty() {
            Err(InvalidValue::Malformed {
                reason: "`call-services` and `services`, the hosts that may be called, must be \
                         given together",
            })
        } else if capabilities.contains(&Capability::WaitForServices) != services.waits() {
            Err(InvalidValue::Malformed {
                reason: "`wait-for-services` and a service with `wait = true` must be given \
                         together",
            })
        } else if capabilities.contains(&Capability::ServeMedia) == media.is_empty() {
            Err(InvalidValue::Malformed {
                reason: "`serve-media` and `media`, the hosts that media may come from, must be \
                         given together",
            })
        } else {
            Ok(Self {
                extension,
                capabilities,
                scripts,
                services,
                media,
            })
        }
    }

    /// Whom they are for.
    #[must_use]
    pub const fn extension(&self) -> &ExtensionId {
        &self.extension
    }

    /// Where scripts that it adds may come from; empty without `add-scripts`.
    #[must_use]
    pub const fn scripts(&self) -> &ScriptSources {
        &self.scripts
    }

    /// The services that it may call; empty without `call-services`.
    #[must_use]
    pub const fn services(&self) -> &ServiceGrants {
        &self.services
    }

    /// The hosts that its media may come from; empty without `serve-media`.
    #[must_use]
    pub const fn media(&self) -> &MediaHosts {
        &self.media
    }

    /// The capabilities; at least one.
    #[must_use]
    pub const fn capabilities(&self) -> &BTreeSet<Capability> {
        &self.capabilities
    }
}

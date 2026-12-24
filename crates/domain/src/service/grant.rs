//! What a site grants a plugin of the services that it declares (contracts/configuration.md,
//! *Policy*).

use std::collections::BTreeMap;
use std::fmt;
use std::net::IpAddr;

use super::{Service, ServiceHost, Services, is_public};
use crate::configuration::InvalidValue;

/// A service that a plugin may call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceGrant {
    host: ServiceHost,
    internal: bool,
    encrypted: bool,
    wait: bool,
}

impl ServiceGrant {
    /// Grants a service of the internet, encrypted, and not to be waited for.
    ///
    /// ```
    /// use domain::service::{ServiceGrant, ServiceHost};
    ///
    /// let grant = ServiceGrant::of(ServiceHost::parse("api.mail.example")?)?;
    /// assert!(!grant.permits([10, 0, 0, 7].into()));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn of(host: ServiceHost) -> Result<Self, InvalidValue> {
        Self::new(host, false, true, false)
    }

    /// Grants a service. One that is `internal` may have any address, and only such a one need not be
    /// `encrypted`. Endpoints may `wait` for it if the grant says so.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for one that is neither internal nor encrypted, and for an address
    /// or a name without a dot that is not internal.
    pub fn new(
        host: ServiceHost,
        internal: bool,
        encrypted: bool,
        wait: bool,
    ) -> Result<Self, InvalidValue> {
        let malformed = |reason| Err(InvalidValue::Malformed { reason });
        if internal || (encrypted && !host.needs_internal()) {
            Ok(Self {
                host,
                internal,
                encrypted,
                wait,
            })
        } else if encrypted {
            malformed("is an address or a name without a dot, and needs `internal = true`")
        } else {
            malformed("may have `encrypted = false` only with `internal = true`")
        }
    }

    /// The grant that a declared `service` at `host` needs. It is as the one that is `granted` already, but
    /// for the right to wait; without one, it permits no more than it must.
    #[must_use]
    pub fn wanted(host: &ServiceHost, service: &Service, granted: Option<&Self>) -> Self {
        Self {
            host: host.clone(),
            internal: granted.map_or_else(|| host.needs_internal(), Self::internal),
            encrypted: granted.is_none_or(Self::encrypted),
            wait: service.waits(),
        }
    }

    /// The service.
    #[must_use]
    pub const fn host(&self) -> &ServiceHost {
        &self.host
    }

    /// Whether it may have addresses that are not of the internet.
    #[must_use]
    pub const fn internal(&self) -> bool {
        self.internal
    }

    /// Whether calls are encrypted.
    #[must_use]
    pub const fn encrypted(&self) -> bool {
        self.encrypted
    }

    /// Whether endpoints may wait for it.
    #[must_use]
    pub const fn wait(&self) -> bool {
        self.wait
    }

    /// Whether a call may go to `address`, to which the host's name leads at that moment.
    #[must_use]
    pub fn permits(&self, address: IpAddr) -> bool {
        self.internal || is_public(address)
    }
}

impl fmt::Display for ServiceGrant {
    /// The grant as the policy writes it: `"api.mail.example"`, or
    /// `{ host = "pay.example:8443", wait = true }`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let host = &self.host;
        if !self.internal && !self.wait {
            return write!(f, "\"{host}\"");
        }
        let more = [
            (self.internal, ", internal = true"),
            (!self.encrypted, ", encrypted = false"),
            (self.wait, ", wait = true"),
        ];
        let more = more.iter().filter(|(given, _)| *given);
        let more: String = more.map(|(_, text)| *text).collect();
        write!(f, "{{ host = \"{host}\"{more} }}")
    }
}

/// The services that a plugin may call: at most [`Self::MAX`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceGrants(BTreeMap<ServiceHost, ServiceGrant>);

impl ServiceGrants {
    /// The most services.
    pub const MAX: usize = 20;

    /// Checks grants together.
    ///
    /// # Errors
    ///
    /// The position of the first that has a problem, and [`InvalidValue::TooMany`] or
    /// [`InvalidValue::Duplicate`].
    pub fn new(grants: Vec<ServiceGrant>) -> Result<Self, (usize, InvalidValue)> {
        if grants.len() > Self::MAX {
            return Err((Self::MAX, InvalidValue::TooMany { max: Self::MAX }));
        }
        let mut all = BTreeMap::new();
        for (position, grant) in grants.into_iter().enumerate() {
            if all.insert(grant.host.clone(), grant).is_some() {
                return Err((position, InvalidValue::Duplicate));
            }
        }
        Ok(Self(all))
    }

    /// The grant for `host`.
    #[must_use]
    pub fn get(&self, host: &ServiceHost) -> Option<&ServiceGrant> {
        self.0.get(host)
    }

    /// The grants, in the order of their hosts.
    pub fn iter(&self) -> impl Iterator<Item = &ServiceGrant> {
        self.0.values()
    }

    /// Those of the `declared` services. One may be waited for only if it is declared so.
    #[must_use]
    pub fn among(&self, declared: &Services) -> Self {
        let both = self.iter().filter_map(|grant| {
            let service = declared.all().get(&grant.host)?;
            let wait = grant.wait && service.waits();
            let grant = ServiceGrant {
                wait,
                ..grant.clone()
            };
            Some((grant.host.clone(), grant))
        });
        Self(both.collect())
    }

    /// The same, none of which may be waited for.
    #[must_use]
    pub(crate) fn without_waiting(mut self) -> Self {
        self.0.values_mut().for_each(|grant| grant.wait = false);
        self
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether one of them may be waited for.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.iter().any(ServiceGrant::wait)
    }
}

//! Where to push telemetry (data-model.md `CollectorEndpoint`, `ExportSettings`; research R4).
//! Only the scheme and host are checked here; the exporter checks the rest of the URL when it is
//! built.

use std::fmt;
use std::net::IpAddr;

/// A kind of telemetry sent to a collector, each to its own path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Metrics, sent to `/v1/metrics`.
    Metrics,
    /// Spans, sent to `/v1/traces`.
    Traces,
}

impl Signal {
    const fn path(self) -> &'static str {
        match self {
            Self::Metrics => "/v1/metrics",
            Self::Traces => "/v1/traces",
        }
    }
}

impl fmt::Display for Signal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Metrics => "metrics",
            Self::Traces => "traces",
        })
    }
}

/// Why a collector address was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EndpointError {
    /// The address is not an `http://host[:port][/path]` URL.
    #[error("`{url}` is not a collector address ({reason}); use http://host[:port][/path]")]
    Invalid {
        /// The address as given.
        url: String,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// The address uses `https`, which is not supported yet (TD-14).
    #[error(
        "`{url}` uses https, but TLS to collectors is not supported yet; run the collector on \
         this host and use an http:// address"
    )]
    Tls {
        /// The address as given.
        url: String,
    },
    /// The address is on another host, and the insecure-remote setting is off.
    #[error(
        "`{url}` is not on this host, so telemetry would cross the network unencrypted; allow \
         insecure remote export to send it anyway"
    )]
    InsecureRemote {
        /// The address as given.
        url: String,
    },
}

/// The base URL of an OTLP/HTTP collector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectorEndpoint {
    url: String,
}

impl CollectorEndpoint {
    /// Checks `url`, ignoring surrounding white space. Hosts other than `localhost`,
    /// `127.0.0.0/8`, and `::1` are refused unless `allow_insecure_remote` is set.
    ///
    /// # Errors
    ///
    /// [`EndpointError`] says why the address was refused, naming it.
    pub fn parse(url: &str, allow_insecure_remote: bool) -> Result<Self, EndpointError> {
        let url = url.trim();
        let invalid = |reason| EndpointError::Invalid {
            url: url.to_owned(),
            reason,
        };
        if url.starts_with("https://") {
            return Err(EndpointError::Tls {
                url: url.to_owned(),
            });
        }
        let rest = url
            .strip_prefix("http://")
            .ok_or_else(|| invalid("it does not start with http://"))?;
        let authority = rest.split('/').next().unwrap_or_default();
        let host = match authority.strip_prefix('[') {
            Some(bracketed) => bracketed
                .split_once(']')
                .map(|(host, _)| host)
                .ok_or_else(|| invalid("its IPv6 address has no closing ]"))?,
            None => authority.split(':').next().unwrap_or_default(),
        };
        if host.is_empty() {
            return Err(invalid("it has no host"));
        }
        if !(allow_insecure_remote || is_loopback(host)) {
            return Err(EndpointError::InsecureRemote {
                url: url.to_owned(),
            });
        }
        Ok(Self {
            url: url.to_owned(),
        })
    }

    /// The URL `signal` is sent to: the base URL, without trailing slashes, and the signal's path.
    #[must_use]
    pub fn signal_url(&self, signal: Signal) -> String {
        format!("{}{}", self.url.trim_end_matches('/'), signal.path())
    }
}

impl fmt::Display for CollectorEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url)
    }
}

/// Whether `host` names this machine.
fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// Export to a collector: present only when an endpoint is configured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportSettings {
    endpoint: CollectorEndpoint,
    spans: bool,
}

impl ExportSettings {
    /// Export metrics to `endpoint`, and spans too when `spans` is set.
    #[must_use]
    pub const fn new(endpoint: CollectorEndpoint, spans: bool) -> Self {
        Self { endpoint, spans }
    }

    /// The collector.
    #[must_use]
    pub const fn endpoint(&self) -> &CollectorEndpoint {
        &self.endpoint
    }

    /// Whether spans are exported as well as metrics.
    #[must_use]
    pub const fn spans(&self) -> bool {
        self.spans
    }
}

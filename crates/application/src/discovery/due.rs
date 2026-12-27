//! When a sitemap is written (specs/038-sitemaps-discovery research R2).

use std::time::Duration;

use domain::configuration::{EnvironmentName, Fingerprint, SiteConfiguration};
use jiff::Timestamp;

use super::ports::Made;

/// What is to be done about a sitemap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// Nothing until this moment, at which something becomes visible; `None`: nothing at all.
    Nothing(Option<Timestamp>),
    /// A new one is written. What is stored is what visitors saw before something became visible, and is
    /// served until then.
    Refresh,
    /// A new one is written. There is none that may be served.
    Make,
}

/// What is to be done at `now` about the sitemap that was `made`, for a site whose sitemap is made for
/// `key`.
///
/// ```
/// # use application::discovery::{Due, due};
/// # use domain::configuration::Fingerprint;
/// let key = Fingerprint::of(b"a site");
/// assert_eq!(due(None, &key, jiff::Timestamp::UNIX_EPOCH), Due::Make);
/// ```
#[must_use]
pub fn due(made: Option<&Made>, key: &Fingerprint, now: Timestamp) -> Due {
    match made {
        Some(made) if made.is_for(key, now) => {
            if made.until.is_some_and(|until| until <= now) {
                Due::Refresh
            } else {
                Due::Nothing(made.until)
            }
        }
        _ => Due::Make,
    }
}

/// All that the sitemap of a site depends on but the time: its configuration, the environment, its
/// extensions with their settings and grants, its content, and the version of `WhisperCMS`.
#[derive(Clone, Copy, Debug)]
pub struct Sources<'a> {
    /// The configuration.
    pub site: &'a SiteConfiguration,
    /// The environment.
    pub environment: &'a EnvironmentName,
    /// The fingerprint of the extensions.
    pub extensions: &'a Fingerprint,
    /// The digest of the content.
    pub content: &'a Fingerprint,
    /// The version of `WhisperCMS`.
    pub version: &'a str,
}

impl Sources<'_> {
    /// The key of a sitemap made from them. The commit is not in it, as one that changes only other files
    /// changes nothing.
    #[must_use]
    pub fn key(&self) -> Fingerprint {
        let Self {
            site,
            environment,
            extensions,
            content,
            version,
        } = self;
        let configuration = site.fingerprint();
        let text = format!(
            "sitemap\n{configuration}\n{environment}\n{extensions}\n{content}\n{version}\n"
        );
        Fingerprint::of(text.as_bytes())
    }
}

/// How long to wait before each further try when a sitemap could not be written: 10 seconds, then twice
/// as long each time, but at most 10 minutes.
pub fn pauses() -> impl Iterator<Item = Duration> {
    let longest = Duration::from_mins(10);
    std::iter::successors(Some(Duration::from_secs(10)), move |pause| {
        Some((*pause * 2).min(longest))
    })
}

//! Whether the instance settings and the site configuration together describe a way to serve.

use std::path::Path;

use domain::serving_way::{ServingWay, WayProblem};

use super::{Invalid, LoadedConfiguration, Problem, ProblemCode};

/// The way in which a server with this configuration would serve. `settings` is the file that problems
/// with the instance settings are reported in.
///
/// # Errors
///
/// [`Invalid`] with every reason why a server would not start.
pub fn check_serving_way(
    loaded: &LoadedConfiguration,
    settings: &Path,
) -> Result<ServingWay, Invalid> {
    ServingWay::of(loaded.settings.server(), loaded.site.base_address()).map_err(|problems| {
        let site = loaded.settings.site_directory().site_configuration();
        let problems = problems.into_iter().map(|problem| {
            let (file, setting) = match problem {
                WayProblem::BaseAddressInsecure | WayProblem::HostNotNameable => {
                    (site.as_path(), "site.base_address")
                }
                WayProblem::Unencrypted { .. } => (settings, "server.listen"),
                WayProblem::ProxyAndCertificate => (settings, "server.behind_proxy"),
                WayProblem::NoEffect { setting } => (settings, setting),
                WayProblem::SamePort => (settings, "server.http_listen"),
                WayProblem::HostTwice => (settings, "server.additional_hosts"),
            };
            Problem::new(ProblemCode::InvalidValue, file, problem.to_string()).setting(setting)
        });
        Invalid::new(problems.collect())
    })
}

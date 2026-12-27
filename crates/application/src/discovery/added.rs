//! Which addresses an extension may add to a sitemap (specs/038-sitemaps-discovery research R5).

use domain::address::{PageNumber, RequestPath, Resolution, Target};
use domain::configuration::SiteConfiguration;
use domain::discovery::NotAdded;
use domain::endpoint::{EndpointTable, Lookup};
use domain::theme::{Routes, SitePath};
use jiff::Timestamp;

use crate::index::{ContentIndex, IndexError};
use crate::visibility::Visitors;

/// The full address of what visitors of `site` find at `address` at `at`, with these `endpoints` and `routes` of its
/// theme, if an extension may add that: a page of a route, an endpoint that anybody can get, or an archive of
/// a date.
///
/// # Errors
///
/// [`IndexError::Damaged`].
pub fn addable<I: ContentIndex>(
    address: &str,
    (index, site): (&I, &SiteConfiguration),
    at: Timestamp,
    (endpoints, routes): (&EndpointTable, Option<&Routes>),
) -> Result<Result<String, NotAdded>, IndexError> {
    let base = site.base_address();
    let good = SitePath::new(address).filter(|_| !address.contains(['?', '#']));
    let request = good.and_then(|path| RequestPath::parse(path.as_str(), base).ok());
    let Some(request) = request else {
        return Ok(Err(NotAdded::NoAddress));
    };
    if let Lookup::Found(found) = endpoints.find(address, "GET")
        && found.endpoint.proof().is_none()
    {
        return Ok(Ok(format!("{}{address}", base.origin())));
    }
    let visitors = Visitors::new(index, at).with_files(site.discovery_files());
    Ok(match visitors.resolve(&request)? {
        Resolution::Found { target, address } => match target.target {
            Target::Date { .. } if target.page == PageNumber::FIRST => Ok(address.written(base)),
            Target::Date { .. } | Target::Search | Target::Feed(_) => Err(NotAdded::Unfit),
            Target::Item(_) | Target::Term(_) | Target::Listing(_) | Target::Author { .. } => {
                Err(NotAdded::Own)
            }
        },
        Resolution::Redirect { .. } | Resolution::File(_) => Err(NotAdded::Unfit),
        Resolution::NotFound => {
            let route = routes.and_then(|routes| routes.address(&request));
            let own = route.map(|(_, _, matched)| matched.address.written(base));
            own.ok_or(NotAdded::Nothing)
        }
    })
}

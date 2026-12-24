//! Whose endpoint an address is (research R3, R4).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{Endpoint, EndpointName, Endpoints, SeenHeader};
use crate::address::{ServersOwn, servers_own};
use crate::policy::ExtensionId;

/// The endpoints that a server has registered. It does not change while the server runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EndpointTable(BTreeMap<ExtensionId, Endpoints>);

/// The endpoint that a request is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found<'a> {
    /// The plugin.
    pub plugin: &'a ExtensionId,
    /// The endpoint's number, from 0.
    pub number: usize,
    /// Its name.
    pub name: &'a EndpointName,
    /// What is declared of it.
    pub endpoint: &'a Endpoint,
    /// The values of the named segments of its path.
    pub segments: BTreeMap<String, String>,
}

/// What is registered at an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup<'a> {
    /// This endpoint answers the request.
    Found(Found<'a>),
    /// There are endpoints, which answer these methods only.
    OtherMethods(Vec<&'static str>),
    /// Nothing.
    Nothing,
}

impl EndpointTable {
    /// The table of these plugins, each with its endpoints.
    #[must_use]
    pub fn new(plugins: impl IntoIterator<Item = (ExtensionId, Endpoints)>) -> Self {
        let with_some = plugins.into_iter().filter(|(_, own)| !own.is_empty());
        Self(with_some.collect())
    }

    /// Whether there is no endpoint.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The plugins that have endpoints, with them.
    #[must_use]
    pub const fn plugins(&self) -> &BTreeMap<ExtensionId, Endpoints> {
        &self.0
    }

    /// The address of the endpoint `name` of `plugin` from the top of the host, as declared: its named
    /// segments have their names.
    #[must_use]
    pub fn address(plugin: &ExtensionId, endpoint: &Endpoint) -> String {
        format!("{}{plugin}/{}", Self::PLACE, endpoint.path())
    }

    /// Where the addresses of all plugins are, from the top of the host.
    pub const PLACE: &'static str = "/_whisper/plugins/";

    /// What a request with this `method` finds at `path`, which is as the caller wrote it, from the
    /// top of the host and without a query. A `/` at the end makes no difference, and neither do
    /// capital letters where the path of the endpoint has no name.
    ///
    /// ```
    /// use domain::endpoint::{EndpointTable, Lookup};
    ///
    /// let none = EndpointTable::default();
    /// assert_eq!(none.find("/_whisper/plugins/acme/shop/paid", "POST"), Lookup::Nothing);
    /// ```
    #[must_use]
    pub fn find(&self, path: &str, method: &str) -> Lookup<'_> {
        let Some(ServersOwn::Plugin(own)) = servers_own(path) else {
            return Lookup::Nothing;
        };
        let Some((plugin, endpoints)) = self.0.get_key_value(&own.plugin) else {
            return Lookup::Nothing;
        };
        let mut others = Vec::new();
        for (number, (name, endpoint)) in endpoints.all().iter().enumerate() {
            let answers = endpoint.method().answers();
            match endpoint.path().matches(&own.rest) {
                Some(segments) if answers.contains(&method) => {
                    return Lookup::Found(Found {
                        plugin,
                        number,
                        name,
                        endpoint,
                        segments,
                    });
                }
                Some(_) => others.extend(answers),
                None => {}
            }
        }
        if others.is_empty() {
            Lookup::Nothing
        } else {
            others.sort_unstable();
            others.dedup();
            Lookup::OtherMethods(others)
        }
    }

    /// One line for each endpoint with all that decides its answers, for fingerprints; nothing if
    /// there is none.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = String::new();
        for (plugin, endpoints) in &self.0 {
            for (name, one) in endpoints.all() {
                let headers: Vec<_> = one.headers().iter().map(SeenHeader::as_str).collect();
                let proof = one.proof().map(ToString::to_string);
                let _ = writeln!(
                    text,
                    "{plugin} {name} {} {} {} {} {}",
                    one.method(),
                    one.path(),
                    one.limit().bytes(),
                    headers.join(","),
                    proof.unwrap_or_default(),
                );
            }
        }
        text
    }
}

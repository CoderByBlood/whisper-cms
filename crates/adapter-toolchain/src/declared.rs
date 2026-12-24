//! The events of plugins, the endpoints, and the services that a project declares, checked as its
//! manifest will be (specs/081-plugin-events, specs/027-plugin-endpoints, and specs/028-outbound-network,
//! contracts/sdk.md of each).

use std::collections::BTreeMap;

use domain::configuration::InvalidValue;
use domain::endpoint::{Endpoint, EndpointName, Endpoints, WrittenEndpoint};
use domain::extension::ShownText;
use domain::plugin_event::{
    Declaration, EventShape, LocalEventName, PluginEventName, ValueName, ValueUse,
};
use domain::service::{Service, ServiceHost, Services, WrittenService};

/// The events that a plugin emits, and those of other plugins that it listens to.
#[derive(Debug, Default)]
pub struct Declared {
    /// Its own.
    pub emits: BTreeMap<LocalEventName, Declaration>,
    /// Those of others, each with the values that the plugin uses.
    pub listens: BTreeMap<PluginEventName, EventShape>,
}

/// Why an event cannot be declared.
fn refused(event: &str, what: &str) -> String {
    format!("the event `{event}` is refused: {what}")
}

/// The shape of `event` whose values have these names and types.
fn shape<'a>(
    event: &str,
    values: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<EventShape, String> {
    let values: Result<Vec<_>, String> = values
        .map(|(name, of)| {
            let wrong =
                |error: InvalidValue| refused(event, &format!("its value `{name}` {error}"));
            ValueName::new(name)
                .and_then(|name| ValueUse::parse(of).map(|of| (name, of)))
                .map_err(wrong)
        })
        .collect();
    values.and_then(|values| {
        EventShape::new(values).map_err(|error| refused(event, &format!("its values {error}")))
    })
}

impl Declared {
    /// Adds the plugin's own event `name`, which means `about`, with the names and types of its values.
    pub fn emit<'a>(
        &mut self,
        name: &str,
        about: Option<&str>,
        values: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<(), String> {
        let about = about.map(|text| ShownText::new(text, ShownText::DESCRIPTION));
        let description = about
            .transpose()
            .map_err(|error| refused(name, &format!("its description {error}")))?;
        let event = LocalEventName::new(name)
            .map_err(|error| refused(name, &format!("its name {error}")))?;
        let shape = shape(name, values)?;
        let declaration = Declaration { shape, description };
        match self.emits.insert(event, declaration) {
            Some(_) => Err(refused(name, "it is declared twice")),
            None => Ok(()),
        }
    }

    /// Adds the event `name` of another plugin, of which the values with these names and types are used.
    pub fn listen<'a>(
        &mut self,
        name: &str,
        values: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<(), String> {
        let event = PluginEventName::parse(name)
            .map_err(|error| refused(name, &format!("its name {error}")))?;
        let shape = shape(name, values)?;
        match self.listens.insert(event, shape) {
            Some(_) => Err(refused(name, "it is listened to twice")),
            None => Ok(()),
        }
    }
}

/// The endpoints of a plugin, one by one.
#[derive(Debug, Default)]
pub struct Serving(BTreeMap<EndpointName, Endpoint>);

impl Serving {
    /// Adds the endpoint `name`, as it is `written`.
    pub fn add(&mut self, name: &str, written: &WrittenEndpoint<'_>) -> Result<(), String> {
        let refused = |what: &str| format!("the endpoint `{name}` is refused: {what}");
        let checked =
            EndpointName::new(name).map_err(|error| refused(&format!("its name {error}")))?;
        let endpoint = Endpoint::read(written).map_err(|problems| {
            let problems: Vec<_> = problems.iter().map(ToString::to_string).collect();
            refused(&problems.join("; "))
        })?;
        match self.0.insert(checked, endpoint) {
            Some(_) => Err(refused("it is declared twice")),
            None => Ok(()),
        }
    }

    /// All of them, together.
    pub fn all(self) -> Result<Endpoints, String> {
        Endpoints::new(self.0).map_err(|conflicts| {
            let conflicts: Vec<_> = conflicts.iter().map(ToString::to_string).collect();
            conflicts.join("\n")
        })
    }
}

/// The services that a plugin calls, one by one.
#[derive(Debug, Default)]
pub struct Calling(BTreeMap<ServiceHost, Service>);

impl Calling {
    /// Adds the service at `host`, as it is `written`.
    pub fn add(&mut self, host: &str, written: &WrittenService<'_>) -> Result<(), String> {
        let refused = |what: &str| format!("the service `{host}` is refused: {what}");
        let checked =
            ServiceHost::parse(host).map_err(|error| refused(&format!("its host {error}")))?;
        let service = Service::read(written).map_err(|problems| {
            let problems: Vec<_> = problems.iter().map(ToString::to_string).collect();
            refused(&problems.join("; "))
        })?;
        match self.0.insert(checked, service) {
            Some(_) => Err(refused("it is declared twice")),
            None => Ok(()),
        }
    }

    /// All of them, together.
    pub fn all(self) -> Result<Services, String> {
        Services::new(self.0).map_err(|error| format!("the services of the plugin {error}"))
    }
}

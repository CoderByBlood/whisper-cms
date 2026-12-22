//! Plugins that emit events and listen to those of others, for the process tests of
//! specs/081-plugin-events.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::extension::{Capability, Need};
use domain::plugin_event::PluginEvent;
use testkit::packages::{Package, modules};

use crate::extensions::acme;

/// The number by which a handler is told of an event of a plugin.
pub const OF_A_PLUGIN: i32 = PluginEvent::NUMBER;

/// The tables of a shop that emits `product.viewed`.
pub const VIEWED: &str = "[emits.\"product.viewed\"]\ndescription = \"Someone looks at a product.\"\n\
    values = { product = \"text\", price = \"number\", note = \"text?\" }\n";

/// The table of a plugin that uses the price of what `acme/shop` emits.
pub const COUNTS: &str =
    "[listens.\"acme/shop:product.viewed\"]\nvalues = { price = \"number\" }\n";

/// The event of [`VIEWED`], with this price.
pub fn viewed(price: u32) -> String {
    format!(r#"{{"event":"product.viewed","data":{{"product":"secret-7","price":{price}}}}}"#)
}

/// The plugin `id` that handles `events` with `module`, has `tables` for events of plugins, and
/// requests what these need, all but the log as optional. Signed.
pub fn plugin(id: &str, events: &[&str], tables: &str, module: &[u8]) -> Package {
    let mut plugin = Package::plugin(id, "1.0.0")
        .subscribing(events)
        .with("module.wasm", module)
        .requesting(Capability::Log, Need::Required)
        .requesting(Capability::ObserveRequests, Need::Optional)
        .requesting(Capability::ProposeResponses, Need::Optional);
    if tables.contains("[emits.") {
        plugin = plugin.requesting(Capability::EmitEvents, Need::Optional);
    }
    plugin.stating(tables).signed(&acme()).unwrap()
}

/// The plugin `id` that emits `emitted` when the page of an item is asked for, and then does what `end`
/// says.
pub fn shop(id: &str, emitted: &[&str], end: &str) -> Package {
    let resolved = domain::extension::EventName::ContentResolved.number();
    let actions: Vec<_> = emitted.iter().map(|one| (resolved, "emit", *one)).collect();
    let module = modules::acting(&actions, end);
    plugin(id, &["content.resolved"], VIEWED, &module)
}

/// The plugin `id` that writes what `acme/shop` tells it to the log.
pub fn counter(id: &str) -> Package {
    let module = modules::acting(&[(OF_A_PLUGIN, "echo", "")], "");
    plugin(id, &[], COUNTS, &module)
}

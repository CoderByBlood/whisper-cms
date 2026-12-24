//! Plugins with endpoints and those who call them, for the process tests of
//! specs/027-plugin-endpoints.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;

use domain::extension::{Capability, Need};
use testkit::http::{Connection, Reply};
use testkit::packages::Package;
use testkit::packages::modules::{self, Handling};

use crate::extensions::acme;
use crate::site_repository::{Site, assert_status};

/// Where the endpoints of `acme/shop` are.
pub const SHOP: &str = "/_whisper/plugins/acme/shop/";

/// The table of the endpoint `name` with this method and path, and with `more` lines.
pub fn endpoint(name: &str, method: &str, path: &str, more: &str) -> String {
    format!("[endpoints.{name}]\nmethod = \"{method}\"\npath = \"{path}\"\n{more}\n")
}

/// The plugin `id` with these `tables`, whose endpoints do what `all` say, in the order of their names.
/// Not signed.
pub fn unsigned(id: &str, tables: &str, all: &[Handling<'_>]) -> Package {
    let mut plugin = Package::plugin(id, "1.0.0")
        .with("module.wasm", &modules::handling(all))
        .requesting(Capability::ServeEndpoints, Need::Optional);
    if tables.contains("[emits.") {
        plugin = plugin.requesting(Capability::EmitEvents, Need::Required);
    }
    plugin.stating(tables)
}

/// The same, signed.
pub fn plugin(id: &str, tables: &str, all: &[Handling<'_>]) -> Package {
    unsigned(id, tables, all).signed(&acme()).unwrap()
}

/// What the server at `address` answers to `message`, sent with `method` and `headers`.
pub fn call(
    address: SocketAddr,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    message: &[u8],
) -> Reply {
    let headers = headers.iter();
    let headers: Vec<_> = headers
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect();
    let length = message.len();
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {length}\r\n{}\r\n",
        headers.concat()
    );
    let mut connection = Connection::open(address).unwrap();
    connection.send(&head).unwrap();
    // A server that refuses the head may close the connection meanwhile.
    let _ = connection.send_bytes(message);
    if method == "HEAD" {
        connection.head().unwrap()
    } else {
        connection.answer().unwrap()
    }
}

/// What it answers to a `POST` of `message`.
pub fn post(address: SocketAddr, target: &str, message: &[u8]) -> Reply {
    call(address, "POST", target, &[], message)
}

/// Stores `secret` as `name` of `environment`.
pub fn store(site: &Site, name: &str, environment: &str, secret: &str) {
    let args = ["secret", "set", name, "--environment", environment];
    let output = site.whisper(&args, &[], Some(secret.as_bytes()));
    assert_status(&output, 0);
}

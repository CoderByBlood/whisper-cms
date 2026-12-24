//! Which addresses a name leads to.

use std::io;
use std::net::IpAddr;

use tokio::net::lookup_host;

/// Finds the addresses of names. Tests give one of their own.
pub trait Lookup: Clone + Send + Sync + 'static {
    /// The addresses of `name`, the best one first. None is as good as an error.
    fn addresses(&self, name: String) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send;
}

/// Asks the operating system, as every other program does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemLookup;

impl Lookup for SystemLookup {
    async fn addresses(&self, name: String) -> io::Result<Vec<IpAddr>> {
        let found = lookup_host((name, 0)).await?;
        Ok(found.map(|address| address.ip()).collect())
    }
}

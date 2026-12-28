//! The addresses that are the server's own, from the top of its host whatever the base address is
//! (specs/027-plugin-endpoints research R3).

use super::path::{HEALTH_ADDRESS, NOTICE_ADDRESS, SERVER, fold};
use super::request::{decode, split};
use crate::policy::ExtensionId;

/// The second segment of the addresses of plugins, as keys write it.
const PLUGINS: &str = "plugins";

/// What an address of the server's own is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServersOwn {
    /// [`HEALTH_ADDRESS`].
    Health,
    /// [`NOTICE_ADDRESS`].
    Notice,
    /// Below the address of a plugin, installed or not.
    Plugin(OfPlugin),
    /// Anything else, at which there is nothing.
    Nothing,
}

/// An address below that of a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfPlugin {
    /// The plugin.
    pub plugin: ExtensionId,
    /// The segments after the plugin's, at least one, decoded.
    pub rest: Vec<String>,
}

/// What `path` is, if it is `/_whisper` or below it. It is as a caller wrote it, from the top of the
/// host and without a query. Segments are compared as those of all addresses.
///
/// ```
/// use domain::address::{HEALTH_ADDRESS, ServersOwn, servers_own};
///
/// assert_eq!(servers_own(HEALTH_ADDRESS), Some(ServersOwn::Health));
/// assert_eq!(servers_own("/_whisper/other"), Some(ServersOwn::Nothing));
/// assert_eq!(servers_own("/about/"), None);
/// ```
#[must_use]
pub fn servers_own(path: &str) -> Option<ServersOwn> {
    let inner = path.strip_prefix('/')?;
    // Every other address of a site is told from these by one byte.
    if !inner.starts_with(['_', '%']) {
        return None;
    }
    let first = inner.split('/').next().and_then(|first| decode(first).ok());
    if first.is_none_or(|first| fold(&first) != SERVER) {
        return None;
    }
    Some(match path {
        HEALTH_ADDRESS => ServersOwn::Health,
        NOTICE_ADDRESS => ServersOwn::Notice,
        _ => of_plugin(path).map_or(ServersOwn::Nothing, ServersOwn::Plugin),
    })
}

/// The plugin that `path` is below, which begins with the first segment of the server's own.
fn of_plugin(path: &str) -> Option<OfPlugin> {
    let segments = split(path).ok()?;
    let segments: Vec<String> = segments
        .into_iter()
        .map(|segment| decode(segment).ok())
        .collect::<Option<_>>()?;
    let [_, plugins, publisher, name, rest @ ..] = segments.as_slice() else {
        return None;
    };
    // No segment has a `/`.
    let plugin = ExtensionId::parse(&fold(&format!("{publisher}/{name}"))).ok()?;
    (fold(plugins) == PLUGINS && !rest.is_empty()).then(|| OfPlugin {
        plugin,
        rest: rest.to_vec(),
    })
}

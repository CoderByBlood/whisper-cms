//! The proxy that a server reaches others through: the `[outbound]` settings, or else the usual variables
//! (specs/028-outbound-network contracts/configuration.md, *Instance settings*; research R5a).

use std::ffi::OsString;

use domain::configuration::{DirectHosts, InvalidValue, OutboundSettings, ProxyAddress, ProxyUser};
use domain::secrets::{SecretName, SecretValue};

use super::Problem;
use super::ingress::{helped, texts};
use super::walk::{Leaf, Walk, take};
use crate::secrets::SecretsError;

/// What stands for no proxy.
const NONE: &str = "none";

/// The help of an address that is refused.
const PROXY_HELP: &str = "write the address of the proxy alone, such as `http://proxy.example.lan:3128`; \
                          its user is `outbound.proxy_user`, and the password of that the secret \
                          `outbound.proxy.password`";

/// The help of a user that is refused.
const USER_HELP: &str =
    "write the name alone; its password is the secret `outbound.proxy.password`";

/// The help of hosts that are refused.
const DIRECT_HELP: &str = "list what is reached without the proxy, such as \
                           `[\"example.lan\", \"10.0.0.0/8\"]`";

/// The variables that name a proxy for `https://` addresses, the first ones first.
const PROXIES: [[&str; 2]; 2] = [["HTTPS_PROXY", "https_proxy"], ["ALL_PROXY", "all_proxy"]];

/// The variables that name what is reached without it.
const DIRECT: [&str; 2] = ["NO_PROXY", "no_proxy"];

/// The settings that say something of a proxy.
const OF_PROXIES: [&str; 2] = ["outbound.proxy_user", "outbound.direct"];

/// How `walk` has others reached; problems go into `problems`.
pub(super) fn outbound(walk: Option<&Walk<'_>>, problems: &mut Vec<Problem>) -> OutboundSettings {
    let leaf = |name| walk.and_then(|walk| walk.leaf(name));
    let address = leaf("outbound.proxy").map(|leaf| {
        let read = leaf.string().and_then(|text| match text {
            NONE => Ok(None),
            text => leaf.check(ProxyAddress::parse(text)).map(Some),
        });
        read.map_err(|found| helped(found, PROXY_HELP))
    });
    if matches!(address, None | Some(Ok(None))) {
        let alone = OF_PROXIES.into_iter().filter_map(leaf);
        problems.extend(alone.map(|leaf| {
            leaf.problem(&InvalidValue::Malformed {
                reason: "is used only when `outbound.proxy` names a proxy",
            })
        }));
    }
    let user = leaf("outbound.proxy_user").map(|leaf| {
        let read = leaf
            .string()
            .and_then(|text| leaf.check(ProxyUser::new(text)));
        read.map_err(|found| helped(found, USER_HELP))
    });
    let user = take(user, problems);
    let direct = take(leaf("outbound.direct").map(direct), problems).unwrap_or_default();
    match take(address, problems) {
        None => OutboundSettings::Variables,
        Some(None) => OutboundSettings::Direct,
        Some(Some(address)) => OutboundSettings::Proxy {
            address,
            user,
            direct,
        },
    }
}

/// The hosts that `leaf` lists.
fn direct(leaf: &Leaf<'_>) -> Result<DirectHosts, Vec<Problem>> {
    let hosts = texts(leaf, DIRECT_HELP, DirectHosts::read)?;
    let hosts = hosts.into_iter().map(|(host, _)| host).collect();
    let hosts = leaf.check(DirectHosts::new(hosts));
    hosts.map_err(|found| helped(found, DIRECT_HELP))
}

/// Where the proxy is named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyOrigin {
    /// In the settings file.
    Setting,
    /// In this variable.
    Variable(&'static str),
}

/// The proxy that the server reaches others through.
#[derive(Debug)]
pub struct OutboundProxy {
    origin: ProxyOrigin,
    host: Option<String>,
    address: Option<SecretValue>,
    direct: String,
}

impl OutboundProxy {
    /// Where it is named.
    #[must_use]
    pub const fn origin(&self) -> ProxyOrigin {
        self.origin
    }

    /// Its host and port, for people; `None` when what names it cannot be read.
    #[must_use]
    pub fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    /// Its address, with the user and password in the form of addresses, if it can be used. Without one,
    /// nothing but `direct` can be reached: nothing goes around a proxy that does not work.
    #[must_use]
    pub const fn address(&self) -> Option<&SecretValue> {
        self.address.as_ref()
    }

    /// The hosts and networks that are reached without it, in the form of `NO_PROXY`.
    #[must_use]
    pub fn direct(&self) -> &str {
        &self.direct
    }
}

/// Why the proxy that is named cannot be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProxyWarning {
    /// The variable has no address of a proxy that is supported. The value may have a password.
    #[error(
        "the variable `{0}` has no `http://` or `https://` address of a proxy, such as \
         `http://proxy.example.lan:3128`"
    )]
    Variable(&'static str),
    /// The password cannot be read.
    #[error("the password of the proxy cannot be read: {0}")]
    Password(SecretsError),
    /// The password cannot be sent.
    #[error("the password of the proxy is not UTF-8, or is too long")]
    Unfit,
}

/// The proxy that `settings` name, or else one of the variables that `variable` gives. `password` reads the
/// secret [`SecretName::proxy_password`], and is asked only when the settings have a user. A proxy that
/// cannot be used is given with the reason.
pub fn outbound_proxy(
    settings: &OutboundSettings,
    variable: impl Fn(&str) -> Option<OsString>,
    password: impl FnOnce(&SecretName) -> Result<SecretValue, SecretsError>,
) -> (Option<OutboundProxy>, Option<ProxyWarning>) {
    match settings {
        OutboundSettings::Direct => (None, None),
        OutboundSettings::Variables => of_variables(&variable),
        OutboundSettings::Proxy {
            address,
            user,
            direct,
        } => {
            let whole = user.as_ref().map_or_else(
                || Ok(address.whole()),
                |user| {
                    let secret = password(&SecretName::proxy_password());
                    let secret = secret.map_err(ProxyWarning::Password)?;
                    address.with_user(user, &secret).ok_or(ProxyWarning::Unfit)
                },
            );
            let (whole, warning) = either(whole);
            let proxy = OutboundProxy {
                origin: ProxyOrigin::Setting,
                host: Some(address.host().to_owned()),
                address: whole,
                direct: direct.iter().collect::<Vec<_>>().join(","),
            };
            (Some(proxy), warning)
        }
    }
}

/// What `result` has, on its side.
fn either<T, E>(result: Result<T, E>) -> (Option<T>, Option<E>) {
    match result {
        Ok(value) => (Some(value), None),
        Err(error) => (None, Some(error)),
    }
}

/// The proxy that a variable names. The first that is not empty counts, also when it cannot be used.
fn of_variables(
    variable: &impl Fn(&str) -> Option<OsString>,
) -> (Option<OutboundProxy>, Option<ProxyWarning>) {
    let set = |names: [&'static str; 2]| {
        // The first that is there counts, also when it is empty, as for other programs.
        let mut set = names
            .iter()
            .filter_map(|name| Some((*name, variable(name)?)));
        set.next().filter(|(_, value)| !value.is_empty())
    };
    let found = PROXIES.into_iter().find_map(set);
    let Some((name, value)) = found else {
        return (None, None);
    };
    let read = value.to_str().and_then(ProxyAddress::of_variable);
    let read = read.map(|(address, whole)| (address.host().to_owned(), whole));
    let warning = read.is_none().then_some(ProxyWarning::Variable(name));
    let (host, address) = read.unzip();
    let direct = set(DIRECT).map(|(_, value)| value.to_string_lossy().into_owned());
    let proxy = OutboundProxy {
        origin: ProxyOrigin::Variable(name),
        host,
        address,
        direct: direct.unwrap_or_default(),
    };
    (Some(proxy), warning)
}

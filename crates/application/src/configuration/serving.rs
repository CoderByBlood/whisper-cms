//! How a server reaches its visitors, as the `[server]` settings give it: the plain port, the
//! additional hosts, and the certificate (specs/019-ingress-controller contracts/configuration.md).

use std::path::{Path, PathBuf};

use domain::configuration::{InvalidValue, ServerSettings};
use domain::notice::NoticeSender;
use domain::serving_way::{
    AuthorityAddress, AutomaticCertificate, CertificateSource, ContactAddress, HostName,
    HttpListen, MAX_ADDITIONAL_HOSTS,
};

use super::ingress::{helped, refused, texts};
use super::walk::{Leaf, Walk, suggestion, take};
use super::{FieldKind, Position, Problem, ProblemCode};

/// The table of a certificate of one's own.
const OWN: &str = "server.certificate";

/// The table of a certificate that the server obtains.
const AUTOMATIC: &str = "server.automatic_certificate";

/// The table of notices.
const NOTICES: &str = "server.notices";

/// The help of a sender of notices that is none.
const NOTICES_HELP: &str = "name the host of the repository; others sign as `github` does";

/// The help of a plain port that is refused.
const HTTP_HELP: &str = "write an IP address and a port, such as `0.0.0.0:80`, or `off`";

/// The help of additional hosts that are refused.
const HOSTS_HELP: &str = "list host names, such as `[\"www.example.com\"]`";

/// The help of terms that are not accepted.
const TERMS_HELP: &str = "read the terms of the certificate authority, for Let's Encrypt at \
                          https://letsencrypt.org/repository/, and write `accept_terms = true` to \
                          accept them; or remove the table";

/// Where `walk` has plain HTTP answered; problems go into `problems`.
pub(super) fn http_listen(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> HttpListen {
    let read = |leaf: &Leaf<'_>| {
        leaf.string()
            .and_then(|text| match text {
                "off" => Ok(HttpListen::Off),
                text => leaf.check(ServerSettings::listen(text)).map(HttpListen::At),
            })
            .map_err(|found| helped(found, HTTP_HELP))
    };
    take(walk.leaf("server.http_listen").map(read), problems).unwrap_or_default()
}

/// Whether `walk` says that a proxy encrypts; problems go into `problems`.
pub(super) fn behind_proxy(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> bool {
    take(
        walk.leaf("server.behind_proxy").map(Leaf::boolean),
        problems,
    )
    .unwrap_or_default()
}

/// The additional hosts of `walk`; problems go into `problems`.
pub(super) fn additional_hosts(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Vec<HostName> {
    let read = |leaf: &Leaf<'_>| {
        let hosts = texts(leaf, HOSTS_HELP, HostName::parse)?;
        if hosts.len() > MAX_ADDITIONAL_HOSTS {
            let error = InvalidValue::TooMany {
                max: MAX_ADDITIONAL_HOSTS,
            };
            return Err(helped(vec![leaf.problem(&error)], HOSTS_HELP));
        }
        let twice: Vec<Problem> = hosts
            .iter()
            .enumerate()
            .filter(|(index, (host, _))| hosts.iter().take(*index).any(|(other, _)| other == host))
            .map(|(_, (host, position))| {
                let message = format!("`{}` names `{}` twice", leaf.setting, host.as_str());
                refused(leaf, *position, message, "remove one of the two")
            })
            .collect();
        if twice.is_empty() {
            Ok(hosts.into_iter().map(|(host, _)| host).collect())
        } else {
            Err(twice)
        }
    };
    take(walk.leaf("server.additional_hosts").map(read), problems).unwrap_or_default()
}

/// Who tells the server of new commits, as `walk` says; problems go into `problems`. One whose repository has no
/// `source` has nowhere to get them from.
pub(super) fn notices(
    walk: &Walk<'_>,
    source: bool,
    problems: &mut Vec<Problem>,
) -> Option<NoticeSender> {
    let read = |leaf: &Leaf<'_>| {
        let text = leaf.string()?;
        NoticeSender::named(text).ok_or_else(|| {
            let names = NoticeSender::ALL.map(NoticeSender::as_str);
            let help = suggestion(&text.to_lowercase(), names.into_iter()).map_or_else(
                || NOTICES_HELP.to_owned(),
                |near| format!("did you mean `{near}`?"),
            );
            let error = InvalidValue::Malformed {
                reason: "must be `github`, `gitlab`, or `forgejo`",
            };
            helped(vec![leaf.problem(&error)], &help)
        })
    };
    if let Some(at) = walk.table_at(NOTICES).filter(|_| !source) {
        let message = format!("`{NOTICES}` needs a `repository` to get new commits from");
        problems.push(
            Problem::new(ProblemCode::InvalidValue, walk.file_path(), message)
                .at(at)
                .setting(NOTICES)
                .help(Some(
                    "name the repository in `repository`, or remove the table".to_owned(),
                )),
        );
    }
    take(walk.leaf("server.notices.from").map(read), problems)
}

/// The certificate that `walk` names, with paths relative to `directory`; problems go into
/// `problems`.
pub(super) fn certificate(
    walk: &Walk<'_>,
    directory: &Path,
    problems: &mut Vec<Problem>,
) -> Option<CertificateSource> {
    let own = walk
        .table_at(OWN)
        .map(|at| own(walk, at, directory, problems));
    let automatic = walk
        .table_at(AUTOMATIC)
        .map(|at| (at, automatic(walk, at, directory, problems)));
    match (own, automatic) {
        (Some(_), Some((at, _))) => {
            let message = format!("`{OWN}` and `{AUTOMATIC}` both name a certificate");
            problems.push(
                Problem::new(ProblemCode::InvalidValue, walk.file_path(), message)
                    .at(at)
                    .setting(AUTOMATIC)
                    .help(Some("remove one of the two tables".to_owned())),
            );
            None
        }
        (own, automatic) => own
            .flatten()
            .or_else(|| automatic.and_then(|(_, automatic)| automatic)),
    }
}

/// The operator's own certificate, whose table is at `at`.
fn own(
    walk: &Walk<'_>,
    at: Position,
    directory: &Path,
    problems: &mut Vec<Problem>,
) -> Option<CertificateSource> {
    let mut path = |name: &str| {
        let path =
            required(walk, at, name, FieldKind::String).and_then(|leaf| file(leaf, directory));
        take(Some(path), problems)
    };
    let chain = path("server.certificate.chain");
    chain
        .zip(path("server.certificate.key"))
        .map(|(chain, key)| CertificateSource::Own { chain, key })
}

/// The automatic certificate, whose table is at `at`.
fn automatic(
    walk: &Walk<'_>,
    at: Position,
    directory: &Path,
    problems: &mut Vec<Problem>,
) -> Option<CertificateSource> {
    let terms = required(
        walk,
        at,
        "server.automatic_certificate.accept_terms",
        FieldKind::Boolean,
    )
    .and_then(|leaf| {
        leaf.boolean().and_then(|accepted| {
            let refused = InvalidValue::Malformed {
                reason: "must be `true`, as no authority gives a certificate without it",
            };
            leaf.check(accepted.then_some(()).ok_or(refused))
        })
    })
    .map_err(|found| helped(found, TERMS_HELP));
    let accepted = take(Some(terms), problems);
    let before = problems.len();
    let leaf = |name: &str| walk.leaf(name);
    let contact = take(
        leaf("server.automatic_certificate.contact").map(|leaf| text(leaf, ContactAddress::parse)),
        problems,
    );
    let authority = take(
        leaf("server.automatic_certificate.authority")
            .map(|leaf| text(leaf, AuthorityAddress::parse)),
        problems,
    );
    let authority_root = take(
        leaf("server.automatic_certificate.authority_root").map(|leaf| file(leaf, directory)),
        problems,
    );
    let sound = problems.len() == before;
    accepted.filter(|()| sound).map(|()| {
        CertificateSource::Automatic(AutomaticCertificate {
            contact,
            authority: authority.unwrap_or_default(),
            authority_root,
        })
    })
}

/// The setting `name` of `kind`, which the table at `at` must have.
fn required<'a, 'b>(
    walk: &'b Walk<'a>,
    at: Position,
    name: &str,
    kind: FieldKind,
) -> Result<&'b Leaf<'a>, Vec<Problem>> {
    walk.leaf(name).ok_or_else(|| {
        let message = format!("the required setting `{name}` is missing");
        vec![
            Problem::new(ProblemCode::MissingSetting, walk.file_path(), message)
                .at(at)
                .setting(name)
                .expected(kind.article()),
        ]
    })
}

/// The path at `leaf`, relative to `directory`.
fn file(leaf: &Leaf<'_>, directory: &Path) -> Result<PathBuf, Vec<Problem>> {
    leaf.string().and_then(|text| {
        let given = if text.is_empty() {
            Err(InvalidValue::Empty)
        } else {
            Ok(directory.join(text))
        };
        leaf.check(given)
    })
}

/// The text at `leaf`, read with `parse`.
fn text<T>(leaf: &Leaf<'_>, parse: fn(&str) -> Result<T, InvalidValue>) -> Result<T, Vec<Problem>> {
    leaf.string().and_then(|text| leaf.check(parse(text)))
}

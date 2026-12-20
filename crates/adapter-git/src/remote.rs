//! Cloning and fetching from local paths and HTTPS remotes (research R3–R5, R8).
//!
//! Credentials go through `gix`'s callback, so the token is read only when the server asks for
//! it, and it is given to `gix` as a password for the fixed user [`TOKEN_USER`]. It is never
//! written into a URL, the repository's configuration, or a credential helper.

use std::cell::{Cell, RefCell};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use application::repository::{GitError, RemoteCredentials};
use domain::configuration::{BranchName, RepositorySource};
use domain::repository::CommitId;
use gix::bstr::ByteSlice;
use gix::credentials::helper::Action;
use gix::credentials::protocol::Outcome;
use gix::protocol::handshake::Ref;
use gix::protocol::transport::client::blocking_io::http;
use gix::refs::Target;
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};
use gix::remote::Direction;
use gix::sec::identity::Credentials;

use crate::branches::{commit_id, contains, object_id};
use crate::{GixRepository, io_error, references, text, working_copy};

/// The user name sent with a token (research R4).
const TOKEN_USER: &str = "x-access-token";

/// What the credentials callback saw, to tell refused credentials from other failures.
#[derive(Debug, Default)]
struct Asked {
    /// The server asked for credentials.
    requested: Cell<bool>,
    /// A token was given to the server.
    given: Cell<bool>,
    /// The server refused the token given.
    erased: Cell<bool>,
    /// Reading the token failed.
    failure: RefCell<Option<GitError>>,
}

/// The remote's address as text, for errors.
fn address(source: &RepositorySource) -> String {
    match source {
        RepositorySource::Local(path) => path.display().to_string(),
        RepositorySource::Remote(address) => address.as_str().to_owned(),
    }
}

/// The remote's URL for `gix`.
fn url(source: &RepositorySource) -> Result<gix::Url, String> {
    match source {
        RepositorySource::Local(path) => gix::Url::try_from(path.as_path()),
        RepositorySource::Remote(address) => {
            gix::url::parse(gix::bstr::BStr::new(address.as_str()))
        }
    }
    .map_err(text)
}

/// Fetches `refspecs` from `source` into `clone` and returns the remote's references and how
/// they matched.
fn fetch_refspecs(
    clone: &GixRepository,
    source: &RepositorySource,
    refspecs: &[String],
    credentials: &impl RemoteCredentials,
) -> Result<gix::remote::fetch::RefMap, GitError> {
    let asked = Asked::default();
    let repository = &clone.repository;
    let fetched = url(source).and_then(|url| {
        let transport = clone.options.trusted.clone().and_then(|pem| {
            repository
                .transport_options(url.to_bstring().as_bstr(), None)
                .ok()
                .flatten()
                .and_then(|options| options.downcast::<http::Options>().ok())
                .map(|mut options| {
                    options.backend = Some(Arc::new(Mutex::new(trusting(pem))));
                    options
                })
        });
        repository
            .remote_at(url)
            .map_err(text)
            .and_then(|remote| {
                remote
                    .with_refspecs(refspecs.iter().map(String::as_str), Direction::Fetch)
                    .map_err(text)
            })
            .and_then(|remote| {
                remote
                    .connect(Direction::Fetch)
                    .map_err(text)
                    .and_then(|connection| {
                        let connection = connection
                            .with_credentials(|action| Ok(answer(action, &asked, credentials)));
                        let connection = match transport {
                            Some(options) => connection.with_transport_options(options),
                            None => connection,
                        };
                        connection
                            .prepare_fetch(
                                gix::progress::Discard,
                                gix::remote::ref_map::Options::default(),
                            )
                            .and_then(|prepared| {
                                prepared.receive(gix::progress::Discard, &AtomicBool::new(false))
                            })
                            .map(|outcome| outcome.ref_map)
                            .map_err(text)
                    })
            })
    });
    fetched.map_err(|reason| {
        asked.failure.take().unwrap_or_else(|| {
            if asked.erased.get() || (asked.requested.get() && !asked.given.get()) {
                GitError::CredentialsRefused {
                    address: address(source),
                    token_stored: asked.given.get(),
                }
            } else {
                GitError::Unreachable {
                    address: address(source),
                    reason,
                }
            }
        })
    })
}

/// The `reqwest` options that trust the PEM root certificate `pem` as well as the platform's.
fn trusting(pem: Arc<[u8]>) -> http::reqwest::Options {
    http::reqwest::Options {
        configure_client: Some(Box::new(
            move |builder: reqwest::blocking::ClientBuilder| -> gix::Result<_> {
                Ok(builder.tls_certs_merge(
                    reqwest::Certificate::from_pem_bundle(&pem).unwrap_or_default(),
                ))
            },
        )),
        configure_request: None,
    }
}

/// The callback's answer to `action`: the stored token when the server asks for credentials.
fn answer(action: Action, asked: &Asked, credentials: &impl RemoteCredentials) -> Option<Outcome> {
    match action {
        Action::Get(context) => {
            asked.requested.set(true);
            match credentials.token() {
                Ok(Some(token)) => {
                    asked.given.set(true);
                    Some(Outcome {
                        credentials: Credentials::UsernamePassword {
                            username: TOKEN_USER.to_owned(),
                            password: String::from_utf8_lossy(token.expose()).into_owned(),
                            oauth_refresh_token: None,
                        },
                        next: context.into(),
                    })
                }
                Ok(None) => None,
                Err(error) => {
                    asked.failure.replace(Some(error));
                    None
                }
            }
        }
        other => {
            asked.erased.set(matches!(other, Action::Erase(_)));
            None
        }
    }
}

/// The full name of the remote-tracking reference of `branch`.
fn tracking(branch: &str) -> String {
    format!("refs/remotes/origin/{branch}")
}

/// Fetches `branches` from `source` into their remote-tracking references, and returns each
/// branch's remote commit, `None` when the remote lacks it. Local branches are not moved.
pub fn fetch(
    clone: &GixRepository,
    source: &RepositorySource,
    branches: &[BranchName],
    credentials: &impl RemoteCredentials,
) -> Result<Vec<(BranchName, Option<CommitId>)>, GitError> {
    let refspecs: Vec<String> = branches
        .iter()
        .map(|branch| {
            format!(
                "+refs/heads/{0}:{1}",
                branch.as_str(),
                tracking(branch.as_str())
            )
        })
        .collect();
    let names = branches.iter().map(|branch| tracking(branch.as_str()));
    references::changing(clone, names, || {
        fetch_refspecs(clone, source, &refspecs, credentials)
    })
    .map(|ref_map| {
        branches
            .iter()
            .map(|branch| {
                let name = format!("refs/heads/{}", branch.as_str());
                let commit = ref_map
                    .remote_refs
                    .iter()
                    .map(Ref::unpack)
                    .find(|(found, _, _)| *found == name.as_bytes())
                    .and_then(|(_, target, peeled)| peeled.or(target))
                    .map(commit_id);
                (branch.clone(), commit)
            })
            .collect()
    })
}

/// Fetches the remote's default branch into the new, empty `clone`, creates the local branch at
/// the commit `trusted` and the remote-tracking reference at the remote's commit, points `HEAD`
/// at the branch, and writes the working copy.
pub fn clone_into(
    clone: &GixRepository,
    source: &RepositorySource,
    trusted: &CommitId,
    credentials: &impl RemoteCredentials,
) -> Result<(), GitError> {
    let missing = || GitError::TrustedCommitMissing {
        commit: trusted.clone(),
    };
    fetch_refspecs(clone, source, &["HEAD".to_owned()], credentials).and_then(|ref_map| {
        let head = ref_map
            .remote_refs
            .iter()
            .find(|reference| reference.unpack().0 == "HEAD");
        match head {
            Some(Ref::Symbolic { target, object, .. }) => {
                let remote = commit_id(object);
                default_branch(target).and_then(|branch| {
                    contains(&clone.repository, &remote, trusted).and_then(|found| {
                        if found {
                            start(clone, &branch, &remote, trusted)
                        } else {
                            Err(missing())
                        }
                    })
                })
            }
            // A remote with no commits, or that advertises no HEAD, contains no commit.
            Some(Ref::Unborn { .. }) | None => Err(missing()),
            Some(_) => Err(GitError::Damaged {
                reason: "the remote's HEAD is detached; it must name a branch".to_owned(),
            }),
        }
    })
}

/// The branch the remote's `HEAD` names with `target`.
fn default_branch(target: &gix::bstr::BString) -> Result<BranchName, GitError> {
    target
        .strip_prefix(b"refs/heads/")
        .and_then(|short| short.to_str().ok())
        .and_then(|short| BranchName::new(short).ok())
        .ok_or_else(|| GitError::Damaged {
            reason: format!("the remote's HEAD names `{target}`, which is not a branch"),
        })
}

/// Creates `branch` at `trusted` and its remote-tracking reference at `remote`, points `HEAD` at
/// the branch, and writes the working copy.
fn start(
    clone: &GixRepository,
    branch: &BranchName,
    remote: &CommitId,
    trusted: &CommitId,
) -> Result<(), GitError> {
    let local = format!("refs/heads/{}", branch.as_str());
    let symbolic = gix::refs::FullName::try_from(local.as_str())
        .ok()
        .map(Target::Symbolic);
    let object = |commit: &CommitId| Some(Target::Object(object_id(commit)));
    // A `BranchName` always makes valid reference names, so no edit is dropped.
    let edits: Vec<RefEdit> = [
        ("HEAD".to_owned(), symbolic),
        (local, object(trusted)),
        (tracking(branch.as_str()), object(remote)),
    ]
    .into_iter()
    .filter_map(|(name, new)| {
        new.and_then(|new| {
            gix::refs::FullName::try_from(name)
                .ok()
                .map(|name| update(name, new))
        })
    })
    .collect();
    clone
        .repository
        .edit_references(edits)
        .map_err(io_error(&clone.path))
        .and_then(|_| working_copy::update(clone).map(drop))
}

/// The edit that sets the reference `name` to `new`, whatever it held.
fn update(name: gix::refs::FullName, new: Target) -> RefEdit {
    RefEdit {
        change: Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: "whisper clone".into(),
            },
            expected: PreviousValue::Any,
            new,
        },
        name,
        deref: false,
    }
}

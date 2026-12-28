//! `whisper serve`: prepares the site and answers its visitors until it is asked to stop
//! (specs/018-server-runtime/contracts/whisper-cli.md).

use std::fs::{self, File, TryLockError};
use std::num::NonZero;
use std::sync::Arc;
use std::time::Duration;

use adapter_config::TomlFiles;
use adapter_http::{Limits, Listening, Notices, Server, ServingCertificates};
use adapter_index::SiteIndex;
use adapter_telemetry::OtelMetrics;
use application::certificates::Step;
use application::configuration::{Overrides, load_settings};
use application::proposals::Mode;
use application::secrets::notice_key;
use application::serving::StartError;
use domain::address::NOTICE_ADDRESS;
use domain::configuration::InstanceSettings;
use domain::policy::PolicySet;
use domain::secrets::SecretName;
use domain::serving_way::{CertificateSource, ServingWay, SiteHosts};
use jiff::Timestamp;
use serde_json::Value;

use crate::announce::{
    Announcement, notices_json, print, refuse, refuse_certificate, refuse_development,
    refuse_start, refuse_way, stopped_line,
};
use crate::certificate::{Keeper, KeptFor};
use crate::choose::{Chosen, Held, choose};
use crate::cli::{ReportFormat, ServeArgs};
use crate::fetch::{Remote, Told};
use crate::follow::{Source, follow, note_served};
use crate::instance::{current_directory, overrides, settings_location, variable};
use crate::instances::{Instances, Manned};
use crate::make::{Bus, Made, Site, Workshop};
use crate::memory::give_back;
use crate::proxy;
use crate::rebuild_index::refuse_invalid;
use crate::report::{ExitStatus, render};
use crate::repository::repositories;
use crate::secret::secrets_status;
use crate::tell::Teller;

/// `whisper serve`.
pub fn run(args: &ServeArgs, metrics: &OtelMetrics) -> ExitStatus {
    let (Ok(status) | Err(status)) = settings(args, metrics).and_then(|settings| {
        let alone = only_server(args.format, &settings)?;
        let repositories = repositories(&settings)
            .map_err(|error| refuse_start(args.format, &StartError::Git(error)))?;
        let workshop = Workshop::new(settings, mode(args), repositories, metrics.clone());
        let ready = prepare(args.format, Arc::new(workshop))?;
        let long = |milliseconds: NonZero<u32>| Duration::from_millis(milliseconds.get().into());
        let status = serve(args.format, ready, (long(args.minute), long(args.making)));
        drop(alone);
        Ok(status)
    });
    status
}

/// The lock that only one server of a site directory has. The system frees it when the process ends,
/// however it ends.
fn only_server(format: ReportFormat, settings: &InstanceSettings) -> Result<File, ExitStatus> {
    let path = settings.site_directory().path();
    fs::create_dir_all(path)
        .and_then(|()| File::create(path.join("serve.lock")))
        .map_err(TryLockError::Error)
        .and_then(|lock| lock.try_lock().map(|()| lock))
        .map_err(|error| {
            let (status, reason, message) = match error {
                TryLockError::WouldBlock => (
                    ExitStatus::TemporaryFailure,
                    "in_use",
                    "another server is running on this site directory; stop it, or give this one a \
                     site directory of its own"
                        .to_owned(),
                ),
                TryLockError::Error(error) => (
                    ExitStatus::CannotCreate,
                    "unwritable",
                    format!("cannot write to {}: {error}", path.display()),
                ),
            };
            refuse(format, reason, &format!("error: {message}\n"), &message);
            status
        })
}

/// How the server shows what plugins do.
const fn mode(args: &ServeArgs) -> Mode {
    if args.development {
        Mode::Development {
            dry_run: args.dry_run,
        }
    } else {
        Mode::Serving
    }
}

/// The instance's settings, with the options and variables of `whisper serve`.
fn settings(args: &ServeArgs, metrics: &OtelMetrics) -> Result<InstanceSettings, ExitStatus> {
    let base = current_directory();
    let location =
        settings_location(args.instance.settings.as_deref(), &base).map_err(|error| {
            refuse(
                args.format,
                "no_settings",
                &render(&error),
                &error.to_string(),
            );
            ExitStatus::Usage
        })?;
    let text = |name| variable(name).map(|value| value.to_string_lossy().into_owned());
    let overrides = Overrides {
        listen: args
            .listen
            .map(|address| address.to_string())
            .or_else(|| text("WHISPER_LISTEN")),
        environment: args
            .environment
            .as_ref()
            .map(ToString::to_string)
            .or_else(|| text("WHISPER_ENVIRONMENT")),
        ..overrides(&args.instance, base)
    };
    load_settings(&TomlFiles, metrics, &location, &overrides)
        .map_err(|invalid| refuse_invalid(args.format, &invalid, "configuration"))
}

/// A server that listens, and the first instance that it will answer from.
struct Ready {
    server: Server,
    site: Site,
    announcement: Announcement,
    /// What keeps the certificate, and what its first step did.
    keeper: Option<(Keeper, Step)>,
    /// The certificate in use, if any is.
    certificates: ServingCertificates,
    /// The loaded extensions.
    events: Bus,
    /// Decides about the commits that come next.
    policy: PolicySet,
    /// Holds the index.
    content: SiteIndex,
    /// Makes the instances that follow.
    workshop: Arc<Workshop>,
    /// The newest commit, if it is not served, and why.
    held: Option<Held>,
    /// What says when to get something from the remote, if the server takes notices.
    told: Option<Told>,
}

/// Does everything that must succeed before the server answers; listening comes last.
fn prepare(format: ReportFormat, workshop: Arc<Workshop>) -> Result<Ready, ExitStatus> {
    let chosen = choose(format, &workshop)?;
    let notices = notices(format, &workshop, &chosen.made.site)?;
    open(format, workshop, chosen, notices)
}

/// What takes the notices that the settings ask for, and where they arrive. The server has this `site`.
///
/// # Errors
///
/// When there is no secret to prove them with, or one that could be guessed.
fn notices(
    format: ReportFormat,
    workshop: &Workshop,
    site: &Site,
) -> Result<Option<(Notices, Told)>, ExitStatus> {
    let Some(from) = workshop.settings.server().notices else {
        return Ok(None);
    };
    let environment = &site.state.environment;
    let (store, keys) = workshop.secrets();
    let key = notice_key(&store, &keys, &workshop.metrics, environment, from).map_err(|error| {
        let help = format!(
            "store the secret that {from} has for this with `whisper secret set {} --environment \
             {environment}`, or remove `[server.notices]` from the settings",
            SecretName::notice()
        );
        let text = format!("{}  = help: {help}\n", render(&error));
        refuse(format, "notice_secret", &text, &error.to_string());
        secrets_status(&error)
    })?;
    if format == ReportFormat::Human {
        let origin = site.site.base_address().origin();
        print(&format!(
            "notices     from {from}, at {origin}{NOTICE_ADDRESS}\n"
        ));
    }
    Ok(Some(Told::by(key)))
}

/// The remote that the settings of `workshop` name, of a server that has these `instances`.
fn remote(workshop: &Workshop, instances: &Arc<Instances>) -> Remote {
    let (store, keys) = workshop.secrets();
    Remote {
        repositories: workshop.repositories.clone(),
        path: workshop.directory().repository(),
        source: workshop.settings.repository().cloned(),
        instances: Arc::clone(instances),
        store,
        keys,
        metrics: workshop.metrics.clone(),
    }
}

/// Finds the way to serve what was `made`, with its certificate if it needs one, and listens.
fn open(
    format: ReportFormat,
    workshop: Arc<Workshop>,
    chosen: Chosen,
    notices: Option<(Notices, Told)>,
) -> Result<Ready, ExitStatus> {
    let Chosen {
        made,
        content,
        used: index,
        held,
    } = chosen;
    let Made {
        site,
        events,
        policy,
        proxy,
        told: (theme, extensions),
    } = made;
    let settings = &workshop.settings;
    let base_address = site.site.base_address();
    let way = ServingWay::of(settings.server(), base_address)
        .map_err(|problems| refuse_way(format, &problems))?;
    // A proxy on this machine may be there for others.
    let proxied = settings.server().behind_proxy;
    let own = matches!(way, ServingWay::SameMachine { .. }) && !proxied;
    if workshop.mode.traces() && !own {
        return Err(refuse_development(format));
    }
    let certificates = ServingCertificates::default();
    let keeper = if let ServingWay::Encrypted {
        source,
        hosts,
        http_listen,
        ..
    } = &way
    {
        let (store, keys) = workshop.secrets();
        let kept = KeptFor {
            hosts: hosts.clone(),
            http: http_listen.is_some(),
            environment: site.state.environment.clone(),
            store: Arc::new(store),
            keys: Arc::new(keys),
        };
        Keeper::start(source, kept, proxy.as_ref(), &certificates, &site.metrics)
            .map(Some)
            .map_err(|error| refuse_certificate(format, &error))?
    } else {
        None
    };
    let authority = match &settings.server().certificate {
        Some(CertificateSource::Automatic(automatic)) => automatic.authority.as_str().to_owned(),
        _ => String::new(),
    };
    let (way, listening) = listening(way, certificates.clone());
    let server = Server::bind(listening).map_err(|error| {
        let help = "stop the program that uses it, or choose another with --listen, \
                    WHISPER_LISTEN, or `listen` under `[server]` in the instance settings\n";
        let text = format!("{}{help}", render(&error));
        refuse(format, "address_unavailable", &text, &error.to_string());
        ExitStatus::Unavailable
    })?;
    let (server, told) = match notices {
        Some((notices, told)) => (server.taking(notices), Some(told)),
        None => (server, None),
    };
    let address = server.address();
    let url = if keeper.is_some() {
        base_address.as_str().to_owned()
    } else {
        format!("http://{address}/")
    };
    let origin = base_address.origin();
    let kept_out = site.discovery.kept_out();
    let public = site.site.public_environment();
    let public = public.map_or_default(ToString::to_string);
    Ok(Ready {
        server: server.trusting(settings.server().trusted_proxies.clone()),
        announcement: Announcement {
            format,
            way,
            mode: workshop.mode,
            authority,
            url,
            address,
            state: site.state.clone(),
            index,
            theme,
            proxy: proxy::report(proxy.as_ref()),
            extensions,
            notices: notices_json(settings.server().notices, &origin),
            kept_out,
            public,
            held_back: held.as_ref().map_or(Value::Null, Held::json),
        },
        site,
        keeper,
        certificates,
        events,
        policy,
        content,
        workshop,
        told,
        held,
    })
}

/// The name of `way`, and where a server listens for it.
fn listening(way: ServingWay, certificates: ServingCertificates) -> (&'static str, Listening) {
    match way {
        ServingWay::SameMachine { listen } => ("same_machine", Listening::SameMachine(listen)),
        ServingWay::BehindProxy { listen, .. } => ("behind_proxy", Listening::BehindProxy(listen)),
        ServingWay::Encrypted {
            listen,
            http_listen,
            source,
            ..
        } => (
            match source {
                CertificateSource::Own { .. } => "own_certificate",
                CertificateSource::Automatic(_) => "automatic_certificate",
            },
            Listening::Encrypted {
                listen,
                http: http_listen,
                certificates,
            },
        ),
    }
}

/// Answers visitors until the server is asked to stop, and looks each `minute` whether the content or the configuration
/// changed. Making an instance for the latter may take so long as `making`.
fn serve(format: ReportFormat, ready: Ready, (minute, making): (Duration, Duration)) -> ExitStatus {
    let Ready {
        server,
        site,
        announcement,
        keeper,
        certificates,
        events,
        policy,
        content,
        workshop,
        told,
        held,
    } = ready;
    let commit = site.state.commit.clone();
    let settings = &workshop.settings;
    let hosts = settings.server().additional_hosts.clone();
    // Its plugins know that it started before the first request is answered (specs/022-event-bus-phases research R10).
    let first = Manned::new((site, events), &content, hosts.clone());
    let metrics = workshop.metrics.clone();
    let instances = Instances::new(first, workshop.indexes(), metrics.clone(), minute);
    let instances = Arc::new(instances);
    // Whoever reads that it serves can rely on the note.
    note_served(&workshop, &instances.site());
    match keeper {
        None => announcement.tell(None),
        Some((keeper, first)) => {
            let waiting = if let Some(facts) = &first.in_use {
                announcement.tell(Some(facts));
                None
            } else {
                announcement.wait();
                Some(announcement)
            };
            let present = Arc::clone(&instances);
            let names = move || SiteHosts::new(present.site().site.base_address(), hosts.clone());
            keeper.keep(first.next, waiting, names);
        }
    }
    let teller = Teller {
        instances: Arc::clone(&instances),
        workshop: Arc::clone(&workshop),
        minute,
    };
    teller.start();
    let source = Source {
        // Every start needs one: without, it was refused.
        trusted: settings.trusted_commit().unwrap_or(&commit).clone(),
        certificates,
        store: Arc::new(content),
        policy,
        workshop: Arc::clone(&workshop),
        making,
        held,
    };
    let brought = follow(Arc::clone(&instances), source, minute);
    let remote = Arc::new(remote(&workshop, &instances));
    remote.ask();
    if let Some(told) = told {
        remote.follow(told, minute, brought);
    }
    give_back();
    let live = instances.live().clone();
    let stopped = server.run(Limits::default(), live, Timestamp::now, metrics);
    instances.stop();
    if format == ReportFormat::Human {
        print(&stopped_line(stopped));
    }
    ExitStatus::Success
}

//! `whisper serve`: prepares the site and answers its visitors until it is asked to stop
//! (specs/018-server-runtime/contracts/whisper-cli.md).

use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Arc;

use adapter_cache::MemoryItems;
use adapter_config::{DocumentFrontMatter, TomlFiles};
use adapter_git::CommitMedia;
use adapter_http::{Limits, Server, Stopped};
use adapter_index::RedbIndex;
use adapter_markup::Markdown;
use adapter_policy::CedarEngine;
use adapter_secrets::FileSecretsStore;
use adapter_signing::SshSignatures;
use adapter_telemetry::OtelMetrics;
use application::configuration::{Overrides, load_settings};
use application::content::Formats;
use application::index::{IndexStore, RebuildError};
use application::repository::SecretCredentials;
use application::serving::{
    IndexUse, ServedSite, ServedState, StartError, StartPorts, StartStep, StartWarning, Started,
    start,
};
use domain::configuration::{Environments, InstanceSettings};
use domain::repository::{BranchUpdate, IntegrityReport};
use jiff::Timestamp;

use crate::cli::{ReportFormat, ServeArgs};
use crate::instance::{current_directory, overrides, settings_location, variable};
use crate::rebuild_index::{items, rebuild_status, refuse_invalid};
use crate::report::{ExitStatus, render};
use crate::repository::{git_status, problem_lines, repositories, token_environment};
use crate::secret::key_source;

/// The most memory that rendered content is kept in, in bytes.
const RENDERED_BYTES: usize = 32 * 1024 * 1024;

/// The index as a server reads it.
type Index = <RedbIndex as IndexStore>::Index;

/// The site as this server answers from it.
type Site = ServedSite<Index, CommitMedia, MemoryItems, Markdown, OtelMetrics>;

/// `whisper serve`.
pub fn run(args: &ServeArgs, metrics: &OtelMetrics) -> ExitStatus {
    let (Ok(status) | Err(status)) = settings(args, metrics)
        .and_then(|settings| prepare(args.format, &settings, metrics))
        .map(|ready| serve(args.format, ready, metrics));
    status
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

/// A server that listens, and the site it will answer from.
struct Ready {
    server: Server,
    site: Site,
    state: ServedState,
    index: IndexUse,
}

/// Does everything that must succeed before the server answers; listening comes last.
fn prepare(
    format: ReportFormat,
    settings: &InstanceSettings,
    metrics: &OtelMetrics,
) -> Result<Ready, ExitStatus> {
    let repositories =
        repositories(settings).map_err(|error| refuse_start(format, &StartError::Git(error)))?;
    let directory = settings.site_directory();
    let store = FileSecretsStore::new(directory.path());
    let keys = key_source(settings);
    let named = settings.server().environment.as_ref();
    let mut used = IndexUse::Built;
    let Started {
        index, site, state, ..
    } = start(
        &StartPorts {
            repositories: &repositories,
            verifier: &SshSignatures,
            files: &TomlFiles,
            engine: &CedarEngine,
            formats: Formats {
                front_matter: &DocumentFrontMatter,
                markup: &Markdown,
            },
            store: &RedbIndex::new(directory.index()),
            metrics,
        },
        settings,
        |environments: Option<&Environments>| {
            SecretCredentials::new(
                &store,
                &keys,
                metrics,
                token_environment(named, environments),
            )
        },
        |step| {
            if let StartStep::Content { index, .. } = step {
                used = index;
            }
            tell(format, &step);
        },
    )
    .map_err(|error| refuse_start(format, &error))?;
    let media = CommitMedia::open(
        &directory.repository(),
        &state.commit,
        &directory.media_cache(),
    )
    .map_err(|error| {
        // The repository was read a moment ago, so it is the folder that cannot be used.
        refuse(format, "unwritable", &render(&error), &error.to_string());
        ExitStatus::CannotCreate
    })?;
    let listen = settings.server().listen;
    if !listen.ip().is_loopback() {
        warn(&format!(
            "warning: other machines can reach {listen}, and the server does not encrypt; put a \
             proxy that does in front of it\n"
        ));
    }
    Server::bind(listen)
        .map(|server| Ready {
            server,
            site: ServedSite {
                index,
                site,
                media,
                rendered: MemoryItems::new(RENDERED_BYTES),
                markup: Markdown,
                metrics: metrics.clone(),
            },
            state,
            index: used,
        })
        .map_err(|error| {
            let help = "stop the program that uses it, or choose another with --listen, \
                        WHISPER_LISTEN, or `listen` under `[server]` in the instance settings\n";
            let text = format!("{}{help}", render(&error));
            refuse(format, "address_unavailable", &text, &error.to_string());
            ExitStatus::Unavailable
        })
}

/// Answers visitors until the server is asked to stop.
fn serve(format: ReportFormat, ready: Ready, metrics: &OtelMetrics) -> ExitStatus {
    let Ready {
        server,
        site,
        state,
        index,
    } = ready;
    let address = server.address();
    print(&match format {
        ReportFormat::Human => format!(
            "serving     http://{address}/  fingerprint {}\n",
            state.fingerprint
        ),
        ReportFormat::Json => format!("{}\n", serving_json(address, &state, index)),
    });
    let stopped = server.run(
        Limits::default(),
        Arc::new(site),
        Timestamp::now,
        metrics.clone(),
    );
    if format == ReportFormat::Human {
        print(&stopped_line(stopped));
    }
    ExitStatus::Success
}

/// What is said after a stop.
fn stopped_line(stopped: Stopped) -> String {
    match stopped.closed {
        0 => "stopped\n".to_owned(),
        closed => format!("stopped; connections closed before they were finished: {closed}\n"),
    }
}

fn serving_json(address: SocketAddr, state: &ServedState, index: IndexUse) -> serde_json::Value {
    serde_json::json!({
        "outcome": "serving",
        "address": address.to_string(),
        "environment": state.environment.as_str(),
        "commit": state.commit.as_str(),
        "fingerprint": state.fingerprint.to_string(),
        "index": index_word(index),
    })
}

const fn index_word(index: IndexUse) -> &'static str {
    match index {
        IndexUse::Reused => "reused",
        IndexUse::Built => "built",
    }
}

/// Says that `step` is done, or what it warns of.
fn tell(format: ReportFormat, step: &StartStep<'_>) {
    let line = match step {
        StartStep::Warning(warning) => {
            warn(&warning_text(warning));
            return;
        }
        StartStep::Repository {
            environment,
            branch,
            commit,
        } => format!("repository  {environment}  {branch}  {}\n", commit.short()),
        StartStep::Integrity => "integrity   no problems\n".to_owned(),
        // The content is checked with the configuration, and the next line tells of both.
        StartStep::Configuration => return,
        StartStep::Content { build, index } => {
            format!("index       {}, {}\n", index_word(*index), items(build))
        }
    };
    if format == ReportFormat::Human {
        print(&line);
    }
}

/// What the operator is told of `warning`, and what they can do.
fn warning_text(warning: &StartWarning) -> String {
    match warning {
        StartWarning::RemoteUnavailable(error) => format!(
            "warning: the remote cannot be used, so the site is served as it was last pulled: \
             {error}\n"
        ),
        StartWarning::Refused(update) => format!(
            "warning: {} ({}): {}; `whisper pull` tells more\n",
            update.environment,
            update.branch,
            refusal_text(update)
        ),
    }
}

/// Why the branch of `update` was not moved to the remote's commit.
fn refusal_text(update: &BranchUpdate) -> String {
    update.refusal.as_ref().map_or_else(
        || "the remote's history was rewritten, so the branch was not moved".to_owned(),
        |refusal| {
            format!(
                "commit {} was refused, so the last verified commit before it is used: {refusal}",
                refusal.commit.short()
            )
        },
    )
}

/// Reports why the site cannot be served, as the command that checks the same thing reports it, and
/// gives that command's status.
fn refuse_start(format: ReportFormat, error: &StartError) -> ExitStatus {
    let (status, text) = match error {
        StartError::Configuration(invalid) => {
            return refuse_invalid(format, invalid, "configuration");
        }
        StartError::Policy(invalid) => return refuse_invalid(format, invalid, "policy"),
        StartError::Index(RebuildError::Invalid(invalid)) => {
            return refuse_invalid(format, invalid, "content");
        }
        StartError::Damaged(report) => (ExitStatus::InvalidInput, damage(report)),
        StartError::EnvironmentRequired { .. } => (ExitStatus::Usage, render(error)),
        StartError::Git(error) => (git_status(error), render(error)),
        StartError::Index(error) => (rebuild_status(error), render(error)),
    };
    refuse(format, error.kind(), &text, &error.to_string());
    status
}

/// The problems of `report`, and where to find what to do.
fn damage(report: &IntegrityReport) -> String {
    format!(
        "{}error: the repository is not sound; correct this, or clone it again into an empty site \
         directory, and check it with `whisper integrity`\n",
        problem_lines(report)
    )
}

/// Reports a refusal: `text` to people, or `reason` and `message` as JSON.
fn refuse(format: ReportFormat, reason: &str, text: &str, message: &str) {
    match format {
        ReportFormat::Human => warn(text),
        ReportFormat::Json => print(&format!(
            "{}\n",
            serde_json::json!({ "outcome": "refused", "reason": reason, "message": message })
        )),
    }
}

/// Writes `text` to standard output at once, ignoring write failures.
fn print(text: &str) {
    let mut output = io::stdout();
    let _ = output
        .write_all(text.as_bytes())
        .and_then(|()| output.flush());
}

/// Writes `text` to standard error, ignoring write failures.
fn warn(text: &str) {
    let _ = io::stderr().write_all(text.as_bytes());
}

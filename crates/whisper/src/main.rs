//! The `whisper` binary: the composition root of WhisperCMS. It parses the command line, sets up
//! telemetry before any work, runs the command, and reports its outcome (contracts/whisper-cli.md,
//! docs/contributing/observability.md).

mod address_resolve;
mod announce;
mod certificate;
mod children;
mod choose;
mod cli;
mod component;
mod component_list;
mod content_list;
mod content_render;
mod crawlers;
mod extension;
mod fetch;
mod follow;
mod init;
mod instance;
mod instances;
mod library;
mod make;
mod memory;
mod menu_show;
mod outbound;
mod parent;
mod proxy;
mod rebuild_index;
mod redirect_list;
mod region_show;
mod report;
mod repository;
mod search;
mod secret;
mod self_test;
mod serve;
mod sitemap;
mod swap;
mod taxonomy_list;
mod tell;
mod theme_add;
mod theme_names;
mod theme_parts;
mod theme_render;
mod theme_take;
mod type_list;
mod validate;

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use adapter_telemetry::{
    CollectorEndpoint, EndpointError, ExportSettings, OtelMetrics, ServiceIdentity, Telemetry,
    TelemetrySettings, use_color,
};
use application::telemetry::catalogue::COMMAND_DURATION;
use application::telemetry::{Label, Metrics};
use clap::Parser;

use crate::cli::{
    AddressCommand, Cli, Command, ComponentCommand, ContentCommand, LibraryCommand, MenuCommand,
    PolicyCommand, RedirectCommand, RegionCommand, TaxonomyCommand, ThemeCommand, TypeCommand,
};
use crate::report::ExitStatus;

/// How long exported telemetry may take to flush at exit (SC-008).
const FLUSH_DEADLINE: Duration = Duration::from_millis(1500);

fn main() -> ExitCode {
    memory::begin();
    // The status is returned rather than passed to `process::exit`, so the process ends normally
    // on every platform (coverage data is written at a normal exit).
    match Cli::try_parse() {
        Ok(cli) => ExitCode::from(run(cli).code()),
        Err(error) => {
            let _ = error.print();
            ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(2))
        }
    }
}

/// Sets up telemetry, runs the command, reports a failure, and flushes telemetry.
fn run(cli: Cli) -> ExitStatus {
    let color = use_color(
        io::stderr().is_terminal(),
        std::env::var_os("NO_COLOR").as_deref(),
    );
    let export = match cli
        .otlp_endpoint
        .as_deref()
        .map(|url| CollectorEndpoint::parse(url, cli.otlp_allow_insecure_remote))
        .transpose()
        .map_err(EndpointRefused::from)
    {
        Ok(endpoint) => endpoint.map(|endpoint| ExportSettings::new(endpoint, cli.otlp_spans)),
        Err(error) => return fail(&error, ExitStatus::Usage),
    };
    let settings = TelemetrySettings::new(
        cli.log.unwrap_or_default(),
        cli.log_format.unwrap_or_default(),
        color,
        ServiceIdentity::new("whisper", env!("CARGO_PKG_VERSION")),
    )
    .with_export(export);
    let telemetry = match Telemetry::init(settings, io::stderr) {
        Ok(telemetry) => telemetry,
        Err(error) => return fail(&error, ExitStatus::Usage),
    };
    // Installed once, before any work, and never replaced (research R2).
    let _ = tracing::dispatcher::set_global_default(telemetry.dispatch().clone());
    let started = Instant::now();
    let status = execute(&cli.command, telemetry.metrics());
    record_duration(telemetry.metrics(), &cli.command, status, started);
    // A failed or late flush is reported as a warning and never changes the status (FR-015).
    let _ = telemetry.shutdown(FLUSH_DEADLINE);
    status
}

/// A refused collector address, with what the operator can do about it.
#[derive(Debug, thiserror::Error)]
#[error("the collector address in --otlp-endpoint or WHISPER_OTLP_ENDPOINT was refused{hint}")]
struct EndpointRefused {
    hint: &'static str,
    #[source]
    source: EndpointError,
}

impl From<EndpointError> for EndpointRefused {
    fn from(source: EndpointError) -> Self {
        let hint = match source {
            EndpointError::InsecureRemote { .. } => {
                "; pass --otlp-allow-insecure-remote to send telemetry to another host"
            }
            _ => "",
        };
        Self { hint, source }
    }
}

/// Runs `command` in a `whisper.command` span and reports its outcome.
fn execute(command: &Command, metrics: &OtelMetrics) -> ExitStatus {
    let _span = tracing::info_span!("whisper.command", command = command.name()).entered();
    match command {
        Command::Validate(args) => validate::run(args, metrics, validate::Check::All),
        Command::Policy(PolicyCommand::Validate(args)) => {
            validate::run(args, metrics, validate::Check::Policy)
        }
        Command::Secret(command) => secret::run(command, metrics),
        Command::Pull(args) => repository::run(args, metrics),
        Command::Integrity(args) => repository::integrity(args, metrics),
        Command::Init(args) => init::run(args, metrics),
        Command::RebuildIndex(args) => rebuild_index::run(args, metrics),
        Command::Content(ContentCommand::List(args)) => content_list::run(args, metrics),
        Command::Content(ContentCommand::Render(args)) => content_render::run(args, metrics),
        Command::Component(ComponentCommand::List(args)) => component_list::run(args, metrics),
        Command::Library(LibraryCommand::List(args)) => library::run(args, metrics),
        Command::Menu(MenuCommand::Show(args)) => menu_show::run(args, metrics),
        Command::Region(RegionCommand::Show(args)) => region_show::run(args, metrics),
        Command::Taxonomy(TaxonomyCommand::List(args)) => taxonomy_list::run(args, metrics),
        Command::Type(TypeCommand::List(args)) => type_list::run(args, metrics),
        Command::Address(AddressCommand::Resolve(args)) => address_resolve::run(args, metrics),
        Command::Search(args) => search::run(args, metrics),
        Command::Redirect(RedirectCommand::List(args)) => redirect_list::run(args, metrics),
        Command::Extension(command) => extension::run(command, metrics),
        Command::Theme(ThemeCommand::Add(args)) => theme_add::run(args, metrics),
        Command::Theme(ThemeCommand::Names(args)) => theme_names::run(args, metrics),
        Command::Theme(ThemeCommand::Render(args)) => theme_render::run(args, metrics),
        Command::Theme(ThemeCommand::Parts(args)) => theme_parts::run(args, metrics),
        Command::Theme(ThemeCommand::Take(args)) => theme_take::run(args, metrics),
        Command::Serve(args) => serve::run(args, metrics),
        Command::SelfTest(args) => match self_test::run(args) {
            Ok(()) => {
                let _ = writeln!(io::stdout(), "self-test passed");
                ExitStatus::Success
            }
            Err(error) => fail(&error, error.status()),
        },
    }
}

/// Records `whisper.command.duration` for `command`, which ended with `status`.
fn record_duration(metrics: &OtelMetrics, command: &Command, status: ExitStatus, started: Instant) {
    metrics.record(
        &COMMAND_DURATION,
        started.elapsed().as_secs_f64(),
        &[
            Label::new("command", command.name()),
            Label::new("outcome", status.outcome()),
        ],
    );
}

/// Writes the report for `error` to standard error, ignoring write failures (FR-013), and returns
/// `status`.
fn fail(error: &impl std::error::Error, status: ExitStatus) -> ExitStatus {
    let _ = io::stderr().write_all(report::render(error).as_bytes());
    status
}

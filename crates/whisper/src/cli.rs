//! The command line (contracts/whisper-cli.md).

use std::net::SocketAddr;
use std::num::NonZero;
use std::path::PathBuf;

use adapter_telemetry::{LogFilter, LogFormat};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use domain::configuration::{EnvironmentName, TimeZoneName};
use domain::template::TemplateName;

/// The command line: global diagnostic options and one command.
#[derive(Parser)]
#[command(
    version,
    about,
    subcommand_required = true,
    arg_required_else_help = false
)]
pub struct Cli {
    /// Which diagnostics to show: `<level>` or `<target>=<level>`, comma-separated; levels are
    /// off, error, warn, info, debug, trace.
    #[arg(long, global = true, env = "WHISPER_LOG", value_name = "FILTER")]
    pub log: Option<LogFilter>,

    /// How diagnostics are written to standard error.
    #[arg(long, global = true, env = "WHISPER_LOG_FORMAT", value_name = "FORMAT")]
    pub log_format: Option<LogFormat>,

    /// Push metrics to the OTLP/HTTP collector at this address, such as
    /// <http://localhost:4318>. Off when not given.
    #[arg(long, global = true, env = "WHISPER_OTLP_ENDPOINT", value_name = "URL")]
    pub otlp_endpoint: Option<String>,

    /// Push spans to the collector as well as metrics.
    #[arg(long, global = true, env = "WHISPER_OTLP_SPANS")]
    pub otlp_spans: bool,

    /// Allow a collector on another host, though telemetry then crosses the network unencrypted.
    #[arg(long, global = true, env = "WHISPER_OTLP_ALLOW_INSECURE_REMOTE")]
    pub otlp_allow_insecure_remote: bool,

    /// The command to run.
    #[command(subcommand)]
    pub command: Command,
}

/// The commands. Each later feature adds variants without changing the existing ones.
#[derive(Subcommand)]
pub enum Command {
    /// Checks the local instance settings, the site configuration, and the policy, and reports
    /// every problem.
    Validate(ValidateArgs),
    /// Works with the site's identities, roles, and policies.
    #[command(subcommand)]
    Policy(PolicyCommand),
    /// Stores, lists, and removes the instance's secrets, and replaces their protection key. No
    /// command takes a value as an argument or prints one.
    #[command(subcommand)]
    Secret(SecretCommand),
    /// Clones the site repository if the site directory has none, pulls every environment
    /// branch, refusing any whose history was rewritten, and updates the working copy.
    Pull(PullArgs),
    /// Checks the site repository without changing it: every environment branch, every object
    /// in their histories, and the working copy.
    Integrity(IntegrityArgs),
    /// Creates a new site: its directory, an empty Git repository, a starter site configuration,
    /// the default roles with one administrator, and the local instance settings.
    Init(InitArgs),
    /// Rebuilds the site's content index from the checked-out commit, once it is verified, has
    /// no uncommitted changes, and its content is valid. The previous index stays until the new
    /// one is complete.
    RebuildIndex(RebuildIndexArgs),
    /// Works with the site's posts and pages.
    #[command(subcommand)]
    Content(ContentCommand),
    /// Works with the site's taxonomies and their terms.
    #[command(subcommand)]
    Taxonomy(TaxonomyCommand),
    /// Works with the site's content types and their custom fields.
    #[command(subcommand)]
    Type(TypeCommand),
    /// Works with the addresses of the site's content.
    #[command(subcommand)]
    Address(AddressCommand),
    /// Searches the site as its search page does, and shows what visitors find at a moment.
    Search(SearchArgs),
    /// Works with the site's menus.
    #[command(subcommand)]
    Menu(MenuCommand),
    /// Works with the regions of the site's theme and the widgets in them.
    #[command(subcommand)]
    Region(RegionCommand),
    /// Works with the components that plugins offer to the site's content.
    #[command(subcommand)]
    Component(ComponentCommand),
    /// Works with the sources of media that the site names.
    #[command(subcommand)]
    Library(LibraryCommand),
    /// Works with the site's redirects.
    #[command(subcommand)]
    Redirect(RedirectCommand),
    /// Checks, seals, and installs extensions.
    #[command(subcommand)]
    Extension(ExtensionCommand),
    /// Adds the default theme to a site, and tries the templates of themes.
    #[command(subcommand)]
    Theme(ThemeCommand),
    /// Serves the site to its visitors over HTTP. First brings the repository up to date and
    /// verifies it, checks the site, and indexes its content; then listens until it is stopped with
    /// Ctrl+C or by the system.
    Serve(ServeArgs),
    /// Exercises diagnostics, metrics, and error reporting; for testing.
    #[command(hide = true)]
    SelfTest(SelfTestArgs),
}

impl Command {
    /// The command's name, as typed.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Validate(_) => "validate",
            Self::Policy(PolicyCommand::Validate(_)) => "policy-validate",
            Self::Secret(SecretCommand::Set(_)) => "secret-set",
            Self::Secret(SecretCommand::List(_)) => "secret-list",
            Self::Secret(SecretCommand::Remove(_)) => "secret-remove",
            Self::Secret(SecretCommand::Rekey(_)) => "secret-rekey",
            Self::Secret(SecretCommand::NewKey(_)) => "secret-new-key",
            Self::Pull(_) => "pull",
            Self::Integrity(_) => "integrity",
            Self::Init(_) => "init",
            Self::RebuildIndex(_) => "rebuild-index",
            Self::Content(ContentCommand::List(_)) => "content-list",
            Self::Content(ContentCommand::Render(_)) => "content-render",
            Self::Taxonomy(TaxonomyCommand::List(_)) => "taxonomy-list",
            Self::Type(TypeCommand::List(_)) => "type-list",
            Self::Address(AddressCommand::Resolve(_)) => "address-resolve",
            Self::Search(_) => "search",
            Self::Menu(MenuCommand::Show(_)) => "menu-show",
            Self::Region(RegionCommand::Show(_)) => "region-show",
            Self::Component(ComponentCommand::List(_)) => "component-list",
            Self::Library(LibraryCommand::List(_)) => "library-list",
            Self::Redirect(RedirectCommand::List(_)) => "redirect-list",
            Self::Extension(ExtensionCommand::Validate(_)) => "extension-validate",
            Self::Extension(ExtensionCommand::Seal(_)) => "extension-seal",
            Self::Extension(ExtensionCommand::Install(_)) => "extension-install",
            Self::Extension(ExtensionCommand::Build(_)) => "extension-build",
            Self::Extension(ExtensionCommand::Test(_)) => "extension-test",
            Self::Extension(ExtensionCommand::New(_)) => "extension-new",
            Self::Theme(ThemeCommand::Add(_)) => "theme-add",
            Self::Theme(ThemeCommand::Names(_)) => "theme-names",
            Self::Theme(ThemeCommand::Render(_)) => "theme-render",
            Self::Theme(ThemeCommand::Parts(_)) => "theme-parts",
            Self::Theme(ThemeCommand::Take(_)) => "theme-take",
            Self::Serve(_) => "serve",
            Self::SelfTest(_) => "self-test",
        }
    }
}

/// The `content` commands (specs/011-publishing-states/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum ContentCommand {
    /// Lists every post, page, and item of a declared type in the content index, with its status
    /// and whether visitors see it at a moment, and when that next changes.
    List(ContentKindArgs),
    /// Prints an item as the safe HTML visitors get at a moment, its links leading to the present
    /// addresses of the items they name.
    Render(ContentRenderArgs),
}

/// Options of `content render` (specs/016-content-rendering/contracts/whisper-cli.md).
#[derive(Args)]
pub struct ContentRenderArgs {
    /// Which site's index to render the item from.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// The item: its path under `content/`, without `.md`, such as `posts/2026/hello`.
    #[arg(value_name = "ITEM")]
    pub item: String,

    /// The moment to render the item for, in a form front matter accepts for dates: a day, a
    /// local date-time in the site's time zone, or a date-time with an offset [default: now].
    #[arg(long, value_name = "MOMENT")]
    pub at: Option<String>,

    /// How to write the item: its HTML alone, or with its outline as JSON.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `content list` (specs/013-custom-content-types/contracts/whisper-cli.md).
#[derive(Args)]
pub struct ContentKindArgs {
    /// The options of every listing.
    #[command(flatten)]
    pub list: ContentListArgs,

    /// Lists only the items of one kind: `posts`, `pages`, or the slug of a type `site.toml`
    /// declares.
    #[arg(long = "type", value_name = "KIND")]
    pub kind: Option<String>,
}

/// The `menu` commands (specs/034-navigation-menus/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum MenuCommand {
    /// Shows the site's menus as visitors see them at a moment, and which entries are left out and why. What
    /// plugins add is not shown, as it depends on the page.
    Show(MenuShowArgs),
}

/// Options of `menu show`.
#[derive(Args)]
pub struct MenuShowArgs {
    /// The menu to show [default: every menu].
    #[arg(value_name = "NAME")]
    pub name: Option<String>,

    /// The options of every listing.
    #[command(flatten)]
    pub list: ContentListArgs,
}

/// The `region` commands (specs/035-theme-regions-widgets/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum RegionCommand {
    /// Shows the regions of the site and its theme with their widgets, as visitors see them at a moment, and which
    /// are left out and why.
    Show(RegionShowArgs),
}

/// Options of `region show`.
#[derive(Args)]
pub struct RegionShowArgs {
    /// The region to show [default: every region].
    #[arg(value_name = "NAME")]
    pub name: Option<String>,

    /// The options of every listing.
    #[command(flatten)]
    pub list: ContentListArgs,
}

/// The `component` commands (specs/036-content-components/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum ComponentCommand {
    /// Lists every component that the site's plugins offer to its content, with its values, an example of its use,
    /// and how often content uses it.
    List(ComponentListArgs),
}

/// Options of `component list`.
#[derive(Args)]
pub struct ComponentListArgs {
    /// The component to list, as content writes it, with each place where it is used; also one that is missing
    /// [default: every component].
    #[arg(value_name = "NAME")]
    pub name: Option<String>,

    /// Which site to read.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// Read this repository, without any local settings.
    #[arg(
        long,
        value_name = "REPOSITORY",
        conflicts_with_all = ["settings", "site_dir", "repository"]
    )]
    pub site: Option<PathBuf>,

    /// How to write the list.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// The `library` commands (specs/037-media-references/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum LibraryCommand {
    /// Lists every source of media that `site.toml` names, with its plugin, the hosts that its media come from or why
    /// it cannot be used, and how many items use it.
    List(LibraryListArgs),
}

/// Options of `library list`.
#[derive(Args)]
pub struct LibraryListArgs {
    /// Which site to read.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// Read this repository, without any local settings.
    #[arg(
        long,
        value_name = "REPOSITORY",
        conflicts_with_all = ["settings", "site_dir", "repository"]
    )]
    pub site: Option<PathBuf>,

    /// How to write the list.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// The `redirect` commands (specs/015-redirects/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum RedirectCommand {
    /// Lists every redirect, declared in `site.toml` or made because an address changed, and where
    /// it leads at a moment.
    List(ContentListArgs),
}

/// The `taxonomy` commands (specs/012-taxonomies/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum TaxonomyCommand {
    /// Lists every taxonomy in the content index and its terms, with how many posts and pages
    /// hold each and how many of those visitors see at a moment. Its options are those of
    /// `content list`.
    List(ContentListArgs),
}

/// The `type` commands (specs/013-custom-content-types/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum TypeCommand {
    /// Lists posts, pages, and every type `site.toml` declares, each with its custom fields and
    /// how many items of it the content index holds.
    List(TypeListArgs),
}

/// The `address` commands (specs/014-permalinks-url-resolution/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum AddressCommand {
    /// Tells what an address names for visitors at a moment: found, a redirect to its canonical
    /// address, or not found.
    Resolve(AddressResolveArgs),
}

/// Options of `address resolve`.
#[derive(Args)]
pub struct AddressResolveArgs {
    /// Which site's index to resolve the address in.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// The address: a path such as `/2026/12/17/hello-world/`, or a full address under the
    /// site's base address. A query and fragment are ignored.
    #[arg(value_name = "ADDRESS")]
    pub address: String,

    /// The moment to resolve the address at, in a form front matter accepts for dates: a day, a
    /// local date-time in the site's time zone, or a date-time with an offset [default: now].
    #[arg(long, value_name = "MOMENT")]
    pub at: Option<String>,

    /// How to write the answer.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `search` (specs/030-site-search/contracts/whisper-cli.md).
#[derive(Args)]
pub struct SearchArgs {
    /// Which site to search, at which moment, and how to write what is found.
    #[command(flatten)]
    pub list: ContentListArgs,

    /// What to look for, as a visitor types it. After `--`, words may begin with `-`.
    #[arg(required = true, value_name = "WORDS")]
    pub words: Vec<String>,

    /// Finds only items of this kind, also one that the site leaves out: `posts`, `pages`, or the slug
    /// of a type `site.toml` declares. May be given more than once.
    #[arg(long = "type", value_name = "KIND")]
    pub kinds: Vec<String>,

    /// The most results to show, from 1 to 100.
    #[arg(long, value_name = "NUMBER", default_value = "20",
        value_parser = clap::value_parser!(u8).range(1..=100))]
    pub limit: u8,
}

/// Options of `type list`.
#[derive(Args)]
pub struct TypeListArgs {
    /// Which site's types to list.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// How to write the listing.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `content list` and `taxonomy list`.
#[derive(Args)]
pub struct ContentListArgs {
    /// Which site's content to list.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// The moment to list visibility at, in a form front matter accepts for dates: a day, a local
    /// date-time in the site's time zone, or a date-time with an offset [default: now].
    #[arg(long, value_name = "MOMENT")]
    pub at: Option<String>,

    /// How to write the listing.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// The `policy` commands.
#[derive(Subcommand)]
pub enum PolicyCommand {
    /// Checks only the policy files of the site, and reports every problem.
    Validate(ValidateArgs),
}

/// The `secret` commands (specs/006-secrets-store/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum SecretCommand {
    /// Stores a secret, replacing any value it had in its environment. The value is read from
    /// standard input, or typed at a prompt that does not echo it.
    Set(SecretArgs),
    /// Lists what is stored: each secret's environment, name, and when it changed; never a value.
    List(ListArgs),
    /// Removes a secret from one environment.
    Remove(SecretArgs),
    /// Re-seals the secrets store with a new protection key; the old key no longer opens it.
    Rekey(RekeyArgs),
    /// Writes a new random protection key to a new file, readable by its owner only.
    NewKey(NewKeyArgs),
}

/// Options of `secret set` and `secret remove`.
#[derive(Args)]
pub struct SecretArgs {
    /// Which site.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// The secret's name: lowercase letters, digits, `.`, `_`, and `-`, such as
    /// `git.remote.token`.
    #[arg(value_name = "NAME")]
    pub name: String,

    /// The environment, as `site.toml` names it [default: the only one, when there is one].
    #[arg(long, value_name = "ENV")]
    pub environment: Option<String>,
}

/// Options of `secret list`.
#[derive(Args)]
pub struct ListArgs {
    /// Which site.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// How to write the list.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `secret rekey`.
#[derive(Args)]
pub struct RekeyArgs {
    /// Which site.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// Re-seal with the key in this file, made by `secret new-key`, instead of a new key saved
    /// in the platform's credential store.
    #[arg(long, value_name = "PATH")]
    pub new_key_file: Option<PathBuf>,
}

/// Options of `secret new-key`.
#[derive(Args)]
pub struct NewKeyArgs {
    /// The new key file; it must not exist.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
}

/// Options of `pull`.
#[derive(Args)]
pub struct PullArgs {
    /// Which site.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// The environment whose `git.remote.token` is sent if the remote asks for credentials
    /// [default: the only one, when there is one]. Before the first clone, any name is accepted.
    #[arg(long, value_name = "ENV")]
    pub environment: Option<String>,

    /// How to write the result.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `integrity`.
#[derive(Args)]
pub struct IntegrityArgs {
    /// Which site.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `self-test`.
#[derive(Args)]
pub struct SelfTestArgs {
    /// Fail with this kind of error instead of passing.
    #[arg(long, value_name = "KIND")]
    pub fail: Option<FailKind>,

    /// Also say what a server tells when making a new instance ends by a fault.
    #[arg(long)]
    pub swap: bool,
}

/// The kinds of failure `self-test` can simulate, one per exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FailKind {
    /// Invalid input (exit status 65).
    Input,
    /// Invalid configuration (exit status 78).
    Configuration,
    /// An unavailable external resource (exit status 69).
    Unavailable,
    /// An internal error (exit status 1).
    Internal,
}

/// The `extension` commands (specs/020-extension-packages/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum ExtensionCommand {
    /// Checks an extension package completely, without running anything of it, and reports every
    /// problem or describes it.
    Validate(ExtensionValidateArgs),
    /// Checks a package, writes the list of its files, and shows how to sign it. Never asks for a
    /// private key.
    Seal(ExtensionSealArgs),
    /// Installs a package in the working copy of a site, if the site's policy trusts its publisher.
    /// Commits nothing.
    Install(ExtensionInstallArgs),
    /// Builds a plugin project in Rust or AssemblyScript into its package folder: its module, and
    /// the manifest that the module's use of the host gives. Never seals or signs
    /// (docs/guide/extensions.md, *Build*).
    Build(ExtensionBuildArgs),
    /// Runs test files against a built plugin, as a server would run it: no site, server,
    /// network, or key is touched (docs/guide/extensions.md, *Test*).
    Test(ExtensionTestArgs),
    /// Writes a new project, of a plugin or a theme in Rust or AssemblyScript, or of a child of another theme,
    /// that builds, tests, and runs unchanged. Nothing is written unless all of it is.
    New(ExtensionNewArgs),
}

/// The languages of `extension new`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum StarterLanguage {
    /// Rust, built with Cargo.
    Rust,
    /// AssemblyScript, built with its compiler on Node.js.
    Assemblyscript,
}

/// The kinds of `extension new`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum StarterKind {
    /// A plugin, which changes how the site behaves.
    Plugin,
    /// A theme, which shows the site's pages.
    Theme,
}

/// Options of `extension new`.
#[derive(Args)]
#[command(group(ArgGroup::new("made").required(true).args(["language", "parent"])))]
pub struct ExtensionNewArgs {
    /// The folder to write the project in, which must not exist or must be empty.
    #[arg(value_name = "FOLDER")]
    pub folder: PathBuf,

    /// The extension's identity, `publisher/name`.
    #[arg(long, value_name = "PUBLISHER/NAME")]
    pub id: String,

    /// Make a child of this theme, which shows a site as its parent does until files are added: a package
    /// folder, or the name of a theme that is installed in the site or comes with WhisperCMS. It has no code, so it
    /// has no language.
    #[arg(
        long,
        value_name = "FOLDER or PUBLISHER/NAME",
        conflicts_with_all = ["kind", "sdk", "media"]
    )]
    pub parent: Option<PathBuf>,

    /// The working copy of the site that the parent is installed in [default: the site of the local
    /// settings, if there are any].
    #[arg(long, value_name = "REPOSITORY", requires = "parent")]
    pub site: Option<PathBuf>,

    /// What the project makes.
    #[arg(long, value_name = "KIND", default_value = "plugin")]
    pub kind: StarterKind,

    /// The language of the project.
    #[arg(long, value_name = "LANGUAGE")]
    pub language: Option<StarterLanguage>,

    /// Make a plugin that provides media: pictures, sounds, videos, and documents that are kept with a service.
    #[arg(long)]
    pub media: bool,

    /// Where the project gets the SDK: a checkout of WhisperCMS, or `git:<tag or commit>` of its
    /// repository. The tag of this version of `whisper` if not given.
    #[arg(long, value_name = "SOURCE")]
    pub sdk: Option<String>,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Where commands for the authors of child themes find the parent of one: the folder that is named, else the site,
/// else `whisper` itself, which holds the default theme (specs/033-child-themes research R12).
#[derive(Args)]
pub struct ParentArgs {
    /// The package folder of the parent of a child theme [default: the one that is installed in the site, or
    /// else the default theme that comes with WhisperCMS].
    #[arg(long, value_name = "FOLDER")]
    pub parent: Option<PathBuf>,

    /// The working copy of the site that the parent is installed in [default: the site of the local
    /// settings, if there are any].
    #[arg(long, value_name = "REPOSITORY")]
    pub site: Option<PathBuf>,
}

/// Options of `extension test`.
#[derive(Args)]
pub struct ExtensionTestArgs {
    /// The folder of the project.
    #[arg(value_name = "PROJECT", default_value = ".")]
    pub project: PathBuf,

    /// The test files; `tests/*.toml` in the project's folder if none are given, and `-` reads
    /// one from standard input.
    #[arg(value_name = "FILE")]
    pub files: Vec<PathBuf>,

    /// The built package; `package` in the project's folder if not given.
    #[arg(long, value_name = "FOLDER")]
    pub package: Option<PathBuf>,

    /// Where its parent is, if it is a child theme.
    #[command(flatten)]
    pub parent: ParentArgs,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `extension build`.
#[derive(Args)]
pub struct ExtensionBuildArgs {
    /// The folder of the project.
    #[arg(value_name = "PROJECT", default_value = ".")]
    pub project: PathBuf,

    /// The package folder to write; `package` in the project's folder if not given.
    #[arg(long, value_name = "FOLDER")]
    pub out: Option<PathBuf>,

    /// Where its parent is, if it is a child theme.
    #[command(flatten)]
    pub parent: ParentArgs,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `extension validate`.
#[derive(Args)]
pub struct ExtensionValidateArgs {
    /// The folder of the package.
    #[arg(value_name = "FOLDER")]
    pub folder: PathBuf,

    /// The package folder of its parent, if it is a child theme [default: the one that is installed in the
    /// site, or else the default theme that comes with WhisperCMS].
    #[arg(long, value_name = "FOLDER")]
    pub parent: Option<PathBuf>,

    /// Also check that the policy in this working copy of a site trusts the publisher's key.
    #[arg(long, value_name = "REPOSITORY")]
    pub site: Option<PathBuf>,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `extension seal`.
#[derive(Args)]
pub struct ExtensionSealArgs {
    /// The folder of the package.
    #[arg(value_name = "FOLDER")]
    pub folder: PathBuf,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `extension install`.
#[derive(Args)]
pub struct ExtensionInstallArgs {
    /// The folder of the package.
    #[arg(value_name = "FOLDER")]
    pub folder: PathBuf,

    /// Install it in the place of another version that is installed.
    #[arg(long)]
    pub replace: bool,

    /// Which site to install it in.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// Install it in this working copy of a site, without any local settings.
    #[arg(
        long,
        value_name = "REPOSITORY",
        conflicts_with_all = ["settings", "site_dir", "repository"]
    )]
    pub site: Option<PathBuf>,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// The options that say which site this instance uses. Each overrides its environment variable,
/// which overrides the settings file; an empty variable counts as unset.
#[derive(Args, Default)]
pub struct InstanceArgs {
    /// The local instance settings file [env: `WHISPER_SETTINGS`] [default: the platform's
    /// location, in docs/guide/configuration.md].
    #[arg(long, value_name = "FILE")]
    pub settings: Option<PathBuf>,

    /// The site directory, instead of the settings file's `site_directory` [env:
    /// `WHISPER_SITE_DIR`].
    #[arg(long, value_name = "DIR")]
    pub site_dir: Option<PathBuf>,

    /// Where the site repository comes from, instead of the settings file's `repository`: a path
    /// or a remote address [env: `WHISPER_REPOSITORY`].
    #[arg(long, value_name = "SOURCE")]
    pub repository: Option<String>,
}

/// An environment's name given as an option.
fn environment(text: &str) -> Result<EnvironmentName, String> {
    EnvironmentName::new(text).map_err(|error| error.to_string())
}

/// The `theme` commands (specs/023-template-engine/contracts/whisper-cli.md).
#[derive(Subcommand)]
pub enum ThemeCommand {
    /// Puts the default theme, which comes with WhisperCMS, in the working copy of a site: its package,
    /// the trust in its publisher, what it is granted, and the setting that names it. Writes only what is
    /// missing, or an older version, and commits nothing.
    Add(ThemeAddArgs),
    /// Prints the names of the templates that an address of a site could be shown with, the most specific one
    /// first, and which of them the site's theme has. The first one that it has is used. Nothing is
    /// written in the site, and nothing need be committed.
    Names(ThemeNamesArgs),
    /// Renders a template of the theme in a folder with a context, and prints the HTML. The folder
    /// need not be signed; nothing is written, and its module is not run.
    Render(ThemeRenderArgs),
    /// Lists every template, asset, and setting of a child theme, and which of them are its parent's.
    Parts(ThemePartsArgs),
    /// Copies files of the parent of a child theme into its project, to change them there. Copies all of them or
    /// none, and never overwrites one.
    Take(ThemeTakeArgs),
}

/// Options of `theme parts` (specs/033-child-themes/contracts/whisper-cli.md).
#[derive(Args)]
pub struct ThemePartsArgs {
    /// The folder of the child theme's project.
    #[arg(value_name = "PROJECT", default_value = ".")]
    pub project: PathBuf,

    /// Where its parent is.
    #[command(flatten)]
    pub parent: ParentArgs,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `theme take`.
#[derive(Args)]
pub struct ThemeTakeArgs {
    /// The files of the parent, such as `templates/parts/footer.html`: `whisper theme parts` lists them.
    #[arg(value_name = "FILE", required = true)]
    pub files: Vec<String>,

    /// The folder of the child theme's project.
    #[arg(long, value_name = "PROJECT", default_value = ".")]
    pub project: PathBuf,

    /// Where its parent is.
    #[command(flatten)]
    pub parent: ParentArgs,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `theme add`.
#[derive(Args)]
pub struct ThemeAddArgs {
    /// Which site to put it in.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// Put it in this working copy of a site, without any local settings.
    #[arg(
        long,
        value_name = "REPOSITORY",
        conflicts_with_all = ["settings", "site_dir", "repository"]
    )]
    pub site: Option<PathBuf>,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `theme names`.
#[derive(Args)]
pub struct ThemeNamesArgs {
    /// The address, such as `/category/guides/`, with its query if it has one.
    #[arg(value_name = "ADDRESS")]
    pub address: String,

    /// Which site it is on.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// Look at this working copy of a site, without any local settings.
    #[arg(
        long,
        value_name = "REPOSITORY",
        conflicts_with_all = ["settings", "site_dir", "repository"]
    )]
    pub site: Option<PathBuf>,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `theme render`.
#[derive(Args)]
pub struct ThemeRenderArgs {
    /// The folder of the theme.
    #[arg(value_name = "FOLDER")]
    pub folder: PathBuf,

    /// The template, such as `post` for `templates/post.html`.
    #[arg(value_name = "TEMPLATE", value_parser = template_name)]
    pub template: TemplateName,

    /// The values the template shows: a JSON file, or TOML when its name ends in `.toml`
    /// [default: none].
    #[arg(long, value_name = "FILE")]
    pub context: Option<PathBuf>,

    /// The IANA time zone that dates are shown in.
    #[arg(long, value_name = "ZONE", default_value = "UTC", value_parser = time_zone)]
    pub time_zone: TimeZoneName,

    /// Where its parent is, if it is a child theme.
    #[command(flatten)]
    pub parent: ParentArgs,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Parses the name of a template.
fn template_name(text: &str) -> Result<TemplateName, String> {
    TemplateName::new(text).map_err(|error| error.to_string())
}

/// Parses a `--time-zone` value.
fn time_zone(text: &str) -> Result<TimeZoneName, String> {
    TimeZoneName::parse(text).map_err(|error| error.to_string())
}

/// Options of `serve` (specs/018-server-runtime/contracts/whisper-cli.md).
#[derive(Args)]
pub struct ServeArgs {
    /// Which site to serve.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// The IP address and port to listen on, such as `0.0.0.0:80` or `[::1]:8080`; port 0 lets the
    /// system choose one [env: `WHISPER_LISTEN`] [default: 127.0.0.1:8080].
    #[arg(long, value_name = "ADDRESS")]
    pub listen: Option<SocketAddr>,

    /// The environment to serve, as `site.toml` names it [env: `WHISPER_ENVIRONMENT`] [default: the
    /// only one, when there is one].
    #[arg(long, value_name = "ENV", value_parser = environment)]
    pub environment: Option<EnvironmentName>,

    /// Show in headers of each page which plugins ran and what became of their proposals. Only for a
    /// server that no other machine can reach.
    #[arg(long)]
    pub development: bool,

    /// Run plugins and show what would become of their proposals, but apply none.
    #[arg(long, requires = "development")]
    pub dry_run: bool,

    /// How long a minute is, in milliseconds: between two looks at the repository, and of every pause that is given in
    /// minutes. Tests of the server do not wait that long; for a site it is always a minute.
    #[arg(
        long,
        hide = true,
        value_name = "MILLISECONDS",
        default_value = "60000"
    )]
    pub minute: NonZero<u32>,

    /// How long making a new instance of the site may take, in milliseconds. For a site it is always 30 minutes.
    #[arg(
        long,
        hide = true,
        value_name = "MILLISECONDS",
        default_value = "1800000"
    )]
    pub making: NonZero<u32>,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `rebuild-index`.
#[derive(Args)]
pub struct RebuildIndexArgs {
    /// Which site's index to rebuild.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// Options of `validate`.
#[derive(Args)]
pub struct ValidateArgs {
    /// Which site to check.
    #[command(flatten)]
    pub instance: InstanceArgs,

    /// Check only this repository, without any local settings, as a site's own CI does.
    #[arg(
        long,
        value_name = "REPOSITORY",
        conflicts_with_all = ["settings", "site_dir", "repository"]
    )]
    pub site: Option<PathBuf>,

    /// How to write the report.
    #[arg(long, value_name = "FORMAT", default_value = "human")]
    pub format: ReportFormat,
}

/// The formats of the `validate` report and the `secret list` output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ReportFormat {
    /// Lines for people: problems on standard error, the result on standard output.
    Human,
    /// One JSON document on standard output (docs/guide/configuration.md).
    Json,
}

/// Options of `init`.
#[derive(Args)]
pub struct InitArgs {
    /// The site directory to create; it must be missing or empty, and its parent must exist.
    #[arg(value_name = "DIRECTORY")]
    pub directory: PathBuf,

    /// Where to write the local instance settings [env: `WHISPER_SETTINGS`] [default: the
    /// platform's location].
    #[arg(long, value_name = "FILE")]
    pub settings: Option<PathBuf>,

    /// The first administrator's name, giving the identity `admin:<NAME>`: lowercase letters,
    /// digits, `-`, `_`, and `.`.
    #[arg(long, value_name = "NAME")]
    pub admin: String,

    /// The administrator's name as shown to people [default: the value of --admin].
    #[arg(long, value_name = "TEXT")]
    pub admin_name: Option<String>,

    /// A file holding the SSH public key the administrator signs commits with, such as
    /// `~/.ssh/id_ed25519.pub`.
    #[arg(long, value_name = "FILE")]
    pub signing_key: Option<PathBuf>,

    /// The site's title [default: the directory's name].
    #[arg(long, value_name = "TEXT")]
    pub title: Option<String>,

    /// The public address the site is served from.
    #[arg(long, value_name = "URL", default_value = "http://localhost:8080/")]
    pub base_address: String,

    /// The IANA time zone dates are shown in.
    #[arg(long, value_name = "NAME", default_value = "UTC")]
    pub time_zone: String,

    /// Where the site repository comes from, if not this new working copy: a path or a remote
    /// address.
    #[arg(long, value_name = "SOURCE")]
    pub repository: Option<String>,

    /// Create the site without the default theme. Visitors then see WhisperCMS's plain built-in pages, until
    /// the site names a theme.
    #[arg(long)]
    pub no_theme: bool,
}

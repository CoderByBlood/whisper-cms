# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Public items added by feature 04. Contract tests live in each crate's `tests/` directory; ports are
also checked by the conformance suites in `testkit`.

## `domain::configuration`

Value types from data-model.md. Each has one checked constructor and read accessors; none has a
public field.

```rust
pub struct SchemaVersion(u32);           // SchemaVersion::site(n), SchemaVersion::settings(n)
pub const SITE_SCHEMA: u32 = 1;
pub const SETTINGS_SCHEMA: u32 = 1;
pub struct SiteTitle(String);            // SiteTitle::new(impl Into<String>) -> Result<Self, InvalidValue>
pub struct SiteDescription(String);      // ::new
pub struct BaseAddress(url::Url);        // ::parse(&str)
pub struct TimeZoneName(String);         // ::parse(&str); UTC is TimeZoneName::utc()
pub struct EnvironmentName(String);      // ::new
pub struct BranchName(String);           // ::new
pub struct Environments(BTreeMap<EnvironmentName, BranchName>); // ::new(BTreeMap<..>)
pub struct SiteConfiguration { .. }      // ::new(title, description, base, tz, environments)
pub struct Fingerprint([u8; 32]);        // SiteConfiguration::fingerprint(&self) -> Fingerprint; Display
pub struct SiteDirectory(PathBuf);       // ::new(PathBuf) — absolute only; repository(), site_configuration()
pub struct RemoteAddress(String);        // ::parse(&str)
pub enum RepositorySource { Local(PathBuf), Remote(RemoteAddress) } // ::parse(&str, base: &Path)
pub struct InstanceSettings { .. }       // ::new(SiteDirectory, Option<RepositorySource>)
pub const SITE_CONFIGURATION_FILE: &str = "site.toml";
pub const REPOSITORY_DIRECTORY: &str = "repository";
```

`InvalidValue` is one `thiserror` enum whose variants name the broken rule and never carry the
rejected value:

| Variant | Meaning |
| ------- | ------- |
| `Empty` | Required text is empty. |
| `TooLong { max, found }` | Longer than `max` characters. |
| `ControlCharacter` | Contains a control character that is not allowed. |
| `SurroundingWhitespace` | Starts or ends with whitespace. |
| `NotAbsolute` | A path or address that must be absolute is not. |
| `Malformed { reason: &'static str }` | Not an address, name, or branch of the required form. |
| `Scheme { allowed: &'static [&'static str] }` | Address scheme not allowed. |
| `Credentials` | Address contains a password, or an `https` user name. |
| `Insecure` | `http://` or `git://` repository address. |
| `UnknownTimeZone { suggestion: Option<&'static str> }` | Not in the bundled database. |
| `TooMany { max }` / `TooFew { min }` | Environment count out of range. |
| `DuplicateBranch { branch_of: EnvironmentName }` | Two environments name one branch (names are not values). |
| `Unsupported { found: u32, newest: u32 }` | Schema version not supported. |

Tests: `crates/domain/tests/it/configuration.rs` (each rule at, inside, and outside its bound; the
fingerprint golden value; equal configurations, equal fingerprints).

## `application::configuration`

```rust
// Parsed files (data-model.md)
pub struct Position { pub line: u32, pub column: u32 }
pub struct Node { pub position: Position, pub value: Value }
pub enum Value { String(String), Integer(i64), Float(f64), Boolean(bool), DateTime(String),
                 Array(Vec<Node>), Table(Vec<(Key, Node)>) }
pub struct Key { pub name: String, pub position: Position }
pub struct SourceFile { pub path: PathBuf, pub root: Node }

// Schemas
pub struct Field { pub name: &'static str, pub kind: FieldKind, pub required: bool,
                   pub default: Option<&'static str>, pub summary: &'static str }
pub enum FieldKind { Integer, String, StringTable }
pub const SITE_SCHEMA: &[Field];
pub const SETTINGS_SCHEMA: &[Field];

// Problems
pub struct Problem { pub code: ProblemCode, pub file: PathBuf, pub position: Option<Position>,
                     pub setting: Option<String>, pub message: String,
                     pub expected: Option<String>, pub help: Option<String> }
pub enum ProblemCode { .. }              // data-model.md; ProblemCode::as_str() gives the kebab name
pub struct Problems { .. }               // iter(), omitted(); at most 50 kept per file
pub const MAX_PROBLEMS_PER_FILE: usize = 50;
pub struct Invalid { pub files: Vec<(PathBuf, Problems)> }   // thiserror; Display: "configuration is invalid (N problems in M files)"

// Pure validation
pub fn validate_site(file: &SourceFile) -> Result<SiteConfiguration, Problems>;
pub fn validate_settings(file: Option<&SourceFile>, overrides: &Overrides)
    -> Result<InstanceSettings, Problems>;
pub fn starter_title(directory_name: &str) -> SiteTitle;   // CLI contract, init

// Loading (use cases)
pub struct Overrides { pub site_directory: Option<PathBuf>, pub repository: Option<String> }
pub enum Origin { Option, Environment, Default }
pub struct SettingsLocation { pub path: PathBuf, pub origin: Origin }
pub struct LoadedConfiguration { pub settings: InstanceSettings, pub site: SiteConfiguration,
                                 pub fingerprint: Fingerprint, pub files: Vec<PathBuf> }
pub fn load(files: &impl ConfigurationFiles, metrics: &impl Metrics,
            location: &SettingsLocation, overrides: &Overrides)
    -> Result<LoadedConfiguration, Invalid>;
pub fn load_site(files: &impl ConfigurationFiles, metrics: &impl Metrics, repository: &Path)
    -> Result<(SiteConfiguration, Fingerprint), Invalid>;

// Creating a site (use case)
pub struct NewSite { pub directory: PathBuf, pub site: SiteConfiguration,
                     pub settings_path: PathBuf, pub repository: Option<RepositorySource> }
pub struct CreatedSite { pub site_directory: SiteDirectory, pub repository: PathBuf,
                         pub site_configuration: PathBuf, pub settings: PathBuf }
pub enum InitError { NotEmpty { path }, SettingsExist { path }, Write(WriteError),
                     Repository(InitializeError) }   // thiserror; rollback already done
pub fn init(files: &impl ConfigurationFiles, repositories: &impl RepositoryInitializer,
            request: &NewSite) -> Result<CreatedSite, InitError>;
```

`load` reads the settings file at `location`. A missing file is a `not-found` problem unless the
origin is `Default` and `overrides.site_directory` is set. It then reads
`<site directory>/repository/site.toml` with links refused. `load_site` reads only `site.toml`.
Both record `whisper.configuration.load.duration` and open span `whisper.configuration.load`
(research R14). `init` follows research R9 and removes everything it created when a step fails.

### Port `ConfigurationFiles`

```rust
pub enum Links { Allowed, Refused }
pub enum ReadError { NotFound, Unreadable { reason: String }, TooLarge { limit: u64 },
                     NotUtf8 { position: Position }, ByteOrderMark, IsLink,
                     Syntax(Vec<(Position, String)>) }
pub enum Prepared { Created, ExistedEmpty }
pub struct WriteError { pub path: PathBuf, pub kind: WriteErrorKind }   // thiserror
pub enum WriteErrorKind { AlreadyExists, NotEmpty, NotADirectory, Io { reason: String } }

pub trait ConfigurationFiles {
    fn read(&self, path: &Path, links: Links) -> Result<SourceFile, ReadError>;
    fn exists(&self, path: &Path) -> bool;
    fn prepare_directory(&self, path: &Path) -> Result<Prepared, WriteError>;
    fn create_directory(&self, path: &Path) -> Result<(), WriteError>;
    fn write_site_configuration(&self, path: &Path, site: &SiteConfiguration)
        -> Result<(), WriteError>;
    fn write_settings(&self, path: &Path, settings: &InstanceSettings) -> Result<(), WriteError>;
    fn remove_file(&self, path: &Path) -> Result<(), WriteError>;
    fn remove_directory(&self, path: &Path) -> Result<(), WriteError>;
}
```

Behavior every implementation must show (conformance suite):

1. `read` of a missing path is `NotFound`.
2. `write_site_configuration` then `read` gives a file that `validate_site` accepts and that equals
   the written configuration, with the same fingerprint; the same holds for settings.
3. `write_*` never replaces an existing file: `AlreadyExists`.
4. `prepare_directory` creates a missing directory whose parent exists (`Created`), accepts an
   empty one (`ExistedEmpty`), refuses one with any entry (`NotEmpty`), and refuses a path whose
   parent does not exist without creating anything (spec edge case). Only `write_settings`
   creates missing parent directories, because the default settings location may not exist yet.
5. `remove_file` and `remove_directory` leave the path absent; `exists` reports it absent.

### Port `RepositoryInitializer`

```rust
pub struct InitializeError { pub path: PathBuf, pub reason: String }   // thiserror
pub trait RepositoryInitializer {
    /// Creates an empty repository with a work tree at `path`, whose HEAD is `refs/heads/main`,
    /// with no commits, independent of any user or system Git configuration.
    fn initialize(&self, path: &Path) -> Result<(), InitializeError>;
}
```

Conformance (through the port only): initializing an absent or empty path succeeds; initializing
the same path again fails with an `InitializeError` naming the path. That `HEAD` names
`refs/heads/main` with no commits is checked in `adapter-git`'s own tests, which can read the
repository.

### Catalogue

`application::telemetry::catalogue` gains `CONFIGURATION_LOAD_DURATION`
(`whisper.configuration.load.duration`, histogram, seconds, label `outcome`: `valid`, `invalid`).

## `adapter-config`

```rust
pub struct TomlFiles;                                   // impl ConfigurationFiles
pub const MAX_FILE_SIZE: u64 = 1024 * 1024;             // every file but site.toml
pub const MAX_SITE_FILE_SIZE: u64 = 4 * 1024 * 1024;    // site.toml, since feature 15
pub fn parse(text: &str) -> Result<Node, Vec<(Position, String)>>;
pub fn render_site_configuration(site: &SiteConfiguration) -> String;   // starter, with comments
pub fn render_settings(settings: &InstanceSettings) -> String;
pub enum Platform { MacOs, Windows, Other }             // Platform::current()
pub fn default_settings_path(platform: Platform, var: impl Fn(&str) -> Option<OsString>)
    -> Option<PathBuf>;                                 // research R7 table
```

Tests: `crates/adapter-config/tests/` — parsing positions and syntax errors, file rules (size,
UTF-8, byte-order mark, links), rendering round trips, default locations for every platform,
property tests for the fingerprint (research R13), and the `ConfigurationFiles` conformance suite
on a temporary directory.

## `adapter-git`

```rust
pub struct GixRepositories;                             // impl RepositoryInitializer
```

Tests: `crates/adapter-git/tests/` — the `RepositoryInitializer` conformance suite on a temporary
directory, and `HEAD` read back with `gix`. Independence from a global Git configuration that sets
`init.defaultBranch` is tested through the `whisper init` process tests, which can set the child's
environment without `unsafe`.

## `testkit`

```rust
pub mod fakes {
    pub struct FakeConfigurationFiles { .. }   // in-memory files; fail_on(Step) injects one failure
    pub struct FakeRepositoryInitializer { .. }
}
pub mod conformance {
    pub mod configuration_files {
        pub fn check(files: &impl ConfigurationFiles, root: &Path,
                     site: &SiteConfiguration, settings: &InstanceSettings) -> Result<(), String>;
    }
    pub mod repository_initializer {
        pub fn check(repositories: &impl RepositoryInitializer, root: &Path) -> Result<(), String>;
    }
}
```

Each suite runs against its fake in `crates/testkit/tests/` and against the real adapter in that
adapter's tests. A suite takes one implementation and works under `root`, which must be empty; it
returns `Err` naming the port and every rule broken, so the caller's test fails with the whole
list. `site` and `settings` are the values written and read back.

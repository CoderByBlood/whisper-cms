# Contract: Library API

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Each item is documented in rustdoc; this file fixes names, behaviour, and errors. Types are in [data-model.md](../data-model.md).

## `domain::extension`

```rust
impl PackagePath { pub fn new(text: &str) -> Result<Self, InvalidValue>; pub fn role(&self) -> Option<FileRole>; pub fn folded(&self) -> String; }
impl Digest { pub fn of(bytes: &[u8]) -> Self; }
impl FileList {
    /// Errors: `FileListError::{TooMany, Duplicate, NotListable}`
    pub fn new(entries: Vec<(PackagePath, Digest)>) -> Result<Self, FileListError>;
    /// Accepts only what `text` gives. Error: the line that is wrong, and why.
    pub fn parse(text: &[u8]) -> Result<Self, FileListError>;
    pub fn text(&self) -> String;
    pub fn fingerprint(&self) -> PackageFingerprint;
    pub fn digest(&self, path: &PackagePath) -> Option<&Digest>;
}
impl ExtensionVersion { pub fn parse(text: &str) -> Result<Self, InvalidValue>; }
impl HostRequirement {
    pub fn parse(text: &str) -> Result<Self, InvalidValue>;
    pub fn check(&self, host: &HostInterface) -> Result<(), Incompatible>;
}
/// `extensions/<publisher>/<name>`. Error: a part that cannot be a folder on every platform, such as `acme.` or `con`.
pub fn installed_at(id: &ExtensionId) -> Result<RepositoryPath, InvalidValue>;
```

## `domain::policy`

```rust
impl Publisher { pub fn new(name: IdentityName, keys: Vec<SigningKey>) -> Result<Self, InvalidValue>; }
impl PolicySet {
    /// Errors: each key of two publishers, `InvalidValue::KeyOfTwoPublishers`, with the key and the publisher who has it first.
    pub fn with_publishers(self, publishers: Vec<Publisher>) -> Result<Self, Vec<InvalidValue>>;
    pub fn publishers(&self) -> impl Iterator<Item = &Publisher>;
    pub fn publisher(&self, name: &IdentityName) -> Option<&Publisher>;
}
```

`StateFingerprint::of` takes one more argument, the digest of the extensions.

## Ports (`application::extensions`)

```rust
/// Reads a package, from a folder or a commit. Never follows links, never writes.
/// Implemented by `PackageFolder` (`adapter-config`) and `CommitPackages` (`application`, over `SiteRepository`).
pub trait PackageFiles {
    /// Entries at any depth below `root`, ordered by path, part by part. Stops after `most` files or `most` folders and says so.
    fn entries(&self, root: &Path, most: usize) -> Result<Entries, ReadError>;
    /// Refuses links, and a file larger than `limit`, of which it reads at most one byte more.
    fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, ReadError>;
}
/// Checks WebAssembly without running it. Adapter: `adapter-wasm`.
pub trait ModuleReader {
    /// One result for each module, in order. The same for the same bytes, on every machine. At most four at the same moment.
    /// Callers give at most 4 MB together, or one larger module. One reader is used for many calls: `WasmModules` keeps its working memory between them.
    /// Errors: `ModuleError::{Component, Invalid { offset, reason }, TooComplex { reason }}`
    fn check(&self, modules: &[&[u8]]) -> Vec<Result<(), ModuleError>>;
}
/// Writes what `seal` adds to a package folder. Adapter: `adapter-config`.
pub trait PackageSeal {
    /// Removes the signature, and only then writes the list. Errors: `WriteError`; then the folder has no signature that does not fit.
    fn seal(&self, folder: &Path, list: &FileList) -> Result<(), WriteError>;
}
/// Places packages in the working copy. Adapter: `adapter-git`.
pub trait PackagePlace {
    /// Writes exactly `files` at `at`, wholly or not at all, and the two files of research R12.
    /// `files` gives each file when it is written; its error ends the install and leaves the working copy as it was.
    /// Errors: `PlaceError::{Occupied, Busy, Source(CheckError), Io}`
    fn place(&self, at: &RepositoryPath, files: impl Iterator<Item = Result<(PackagePath, Vec<u8>), CheckError>>, replace: bool) -> Result<(), PlaceError>;
    /// Puts back what an interrupted replacement left; says whether there was one.
    fn recover(&self) -> Result<bool, PlaceError>;
    /// The place of one that waits to be put back. Reads only.
    fn unfinished(&self) -> Result<Option<RepositoryPath>, PlaceError>;
}
```

`SignatureVerifier::verify(&self, content: SignedContent, signature: &[u8], payload: &[u8])`: for `ExtensionPackage` the namespace is `whispercms-extension`, and the signature must be, byte for byte, as `ssh-keygen` writes it.

## Use cases (`application::extensions`)

```rust
/// Every check of data-model.md, in its order. Runs in the span `whisper.extension.check` and counts the outcome.
/// `expected` is the place it was found at; `publishers` is `None` when trust is not to be checked.
pub fn check_package(ports: &CheckPorts<..>, folder: &Path, expected: Option<&ExtensionId>, publishers: Option<&PolicySet>, operation: Operation) -> Result<CheckedPackage, CheckError>;
pub enum CheckError { NotFound, Unreadable { reason: String }, Refused(Invalid) }

impl CheckedPackage {
    /// The file as it was checked. Error: `CheckError::Refused` with `changed-file` when it no longer is.
    pub fn read(&self, files: &impl PackageFiles, folder: &Path, path: &PackagePath) -> Result<Vec<u8>, CheckError>;
}

/// Every package under `extensions/`; an absent folder has none. Never fails because of a package.
pub fn check_installed(ports: &CheckPorts<..>, top: &Path, publishers: Option<&PolicySet>) -> InstalledExtensions;

/// Checks all but the list and the signature, then writes the list if there is no problem.
pub fn seal_package(..) -> Result<Sealed, SealError>;
pub enum SealOutcome { Sealed, SignatureRemoved, AlreadySigned }

/// Recovers, checks, compares with what is installed, and places. Writes nothing unless every check passed.
pub fn install_package(..) -> Result<Installed, InstallError>;
pub enum InstallOutcome { Installed, Replaced { from: Option<ExtensionVersion> }, Unchanged }
// `Check` also for `PlaceError::Source`: a file changed between the check and the copy.
pub enum InstallError { Check(CheckError), Policy(Invalid), AlreadyInstalled { installed: Option<ExtensionVersion>, offered: ExtensionVersion }, InsideSite, Place(PlaceError) }
```

`Unchanged` only if the installed package passes every check and has the same list and signature.

## `application::serving`

`StartPorts` gains `modules: &W`. After `Configuration` and before `Content`, `start` checks the packages of the served commit and tells `StartStep::Extensions(&InstalledExtensions)`. Each refused one is also `StartWarning::Extension(RefusedPackage)`.
`Started` gains `extensions: InstalledExtensions`. No refused package keeps a server from starting; a Git error does, which `CommitPackages::failure()` gives after the check.

## Fakes and conformance suites (`testkit`)

`FakePackageFiles`, `FakeModuleReader`, `FakePackageSeal`, `FakePackagePlace`, with suites `package_files`, `module_reader`, `package_seal`, `package_place`; `signature_verifier` is extended. `testkit::packages` makes and signs packages, and modules of any shape, including those of research R7.

## Telemetry

| Metric | Labels |
|--------|--------|
| `whisper.extension.checks` (counter) | `operation`: `validate`, `seal`, `install`, `load`; `outcome`: `accepted`, `refused`; `reason`: a problem code or `none` |
| `whisper.extension.check.duration` (histogram, seconds) | `operation` |

Ids are in spans and logs, not in labels. No file contents anywhere.

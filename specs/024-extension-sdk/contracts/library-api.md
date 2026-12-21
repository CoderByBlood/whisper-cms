# Contract: Library API of the Server Side

What `domain`, `application`, the adapters, and `testkit` add. The guest SDKs are in sdk-rust.md and sdk-assemblyscript.md.

## `domain`

| Item | Contract |
|------|----------|
| `extension::project::{Language, ProjectSettings, SettingsProblem}` | the settings of a plugin project (data-model.md). `ProjectSettings::new(…) -> Result<Self, Vec<SettingsProblem>>` reports every invalid value, each with its manifest field, its setting, and its problem code |
| `extension::project::compose(settings, built: &Built, shape: &ModuleShape) -> Result<Manifest, Vec<SettingsProblem>>` | the generated manifest of research R10. Pure. Refuses an `optional` capability that the module does not use |
| `Manifest::to_toml(&self) -> String` | the canonical text of data-model.md. Parsing it with the manifest parser gives the same `Manifest` (a property test) |
| `extension::trial::{TestFile, Trial, Step, Inputs, Expectation, Outcome, StepResult, Difference}` | data-model.md |
| `Inputs::event(&self) -> Event` | the event as a server would build it, through `Event::request` and the rest |
| `Expectation::compare(&self, &StepResult) -> Vec<Difference>` | the differences, in the order of data-model.md's fields. Empty when everything that is given holds |
| `extension::starter::{StarterSpec, SdkSource, StarterFile}` | data-model.md |

## `application`

| Item | Contract |
|------|----------|
| `trait Toolchain` (port) | `fn language(&self, project: &Path) -> Result<Language, ToolchainError>`; `fn settings(&self, project, language) -> Result<RawSettings, ToolchainError>`; `fn compile(&self, project, language) -> Result<Built, ToolchainError>`. `ToolchainError`: `NoProject { project }`, `Missing { tool, install }`, `Failed { output }`, `Refused { reason }`. The compiler's output reaches the user unchanged |
| `extensions::build::build(ports: &BuildPorts<'_, T, D, W, F>, project, out) -> Result<BuildReport, BuildError>` | research R11: settings, compile, check the module with `ModuleReader` and `HostInterface::misuses`, compose and check the manifest, and write the folder through `PackageFolder`. `BuildPorts` holds the `Toolchain`, the `ConfigurationFiles` that parse the written manifest back, the `ModuleReader`, and the `PackageFolder`. `BuildError`: `Toolchain(ToolchainError)`, `Invalid(Invalid)` with each problem's code, `Folder(FolderError)`; `BuildReport`: the folder, the language, the manifest, and the module's size. Runs in the span `whisper.extension.build` |
| `trait PackageFolder` (port) | `fn replace(&self, folder, files: &[(PackagePath, Vec<u8>)]) -> Result<(), FolderError>`: writes the files, and removes a stale list of files and signature. Refuses a folder with other files (`FolderError::Occupied`); `FolderError::Io` |
| `extensions::trial::run(ports: &TrialPorts<'_, S, M>, package: &TrialPackage<S::Module>, file: &TestFile) -> Vec<TrialReport>` | research R12. The same check, `Access::decide`, `invoke`, budgets, and quarantine as a server. Each trial gets fresh `ExtensionStates`, from `ports.states()` |
| `extensions::trial::load(ports, folder) -> Result<TrialPackage<M>, CheckError>` | the package check without the file list and signature |
| `extensions::invoke_observed(…) -> (Invoked, Option<Invocation>)` | `invoke`, also returning the invocation when it ran. `invoke` keeps its contract and calls it |
| `extensions::starter::files(spec: &StarterSpec) -> Vec<StarterFile>` | the files of research R15, with every placeholder filled. Pure |

## Adapters

| Item | Contract |
|------|----------|
| `adapter_toolchain::Compilers` | implements `Toolchain`: `cargo` and Node with AssemblyScript and Binaryen, as research R11, R5, and R6. Runs programs only in the project's folder and its target directory |
| `adapter_toolchain::Folders` | implements `PackageFolder` on the file system, writing each file through a temporary file in the same folder |
| `adapter_config::test_file(text: &str, manifest: &Manifest) -> Result<TestFile, Vec<TestFileProblem>>` | parses contracts/test-file.md. `TestFileProblem` has the line, column, and problem. Checks event names, inputs, and grants against the manifest |

## `testkit`

| Item | Contract |
|------|----------|
| `fakes::toolchain::FakeToolchain` | a `Toolchain` that gives settings, built modules (from WAT), or errors as set up |
| `conformance::toolchain::*` | what every `Toolchain` must do: a missing project, both or neither manifest, settings read as given, and a compile of a known-good project giving its handled events. `adapter-toolchain` runs it on fixture projects; the fake runs it on its own set-up |
| `fakes::folder::MemoryFolder`, `conformance::folder::*` | the same for `PackageFolder` |

# Contract: Library API (feature 05)

> Signatures and sample output are as this feature built them. Later features changed some; the documentation in the code is what counts.

Public items other crates rely on. Each is covered by contract tests in the owning crate's
`tests/` directory; ports are also checked by conformance suites in `testkit`.

## `domain::policy`

```rust
pub enum IdentityKind { Admin, System, Extension }
pub struct IdentityName(..);      // new(String) -> Result<Self, InvalidValue>; as_str
pub struct ExtensionId(..);       // parse(&str) -> Result<Self, InvalidValue>; Display
pub enum SystemIdentity { Server } // parse, as_str, ALL
pub enum IdentityId { Admin(IdentityName), System(SystemIdentity), Extension(ExtensionId) }
impl IdentityId { pub fn parse(&str) -> Result<Self, InvalidValue>; pub fn kind(&self) -> IdentityKind; }
impl Display for IdentityId;      // "admin:ana"
pub struct DisplayName(..);       // new(String) -> Result<Self, InvalidValue>
pub struct RoleName(..);          // new(String) -> Result<Self, InvalidValue>

pub enum Action { /* research R8 */ }
impl Action {
    pub const ALL: [Action; N];
    pub fn as_str(self) -> &'static str;
    pub fn parse(&str) -> Option<Action>;
    pub fn description(self) -> &'static str;
    pub fn scope(self) -> Scope;               // Item, Site, or Path (feature 08)
    pub fn allowed_kinds(self) -> &'static [IdentityKind];
}
pub enum ItemKind { Post, Page, Media }
pub enum Status { Draft, Scheduled, Published, Private }
pub struct Condition { pub own: bool, pub kinds: BTreeSet<ItemKind>, pub statuses: BTreeSet<Status> }
pub struct Grant { .. }           // new(Action, Condition) -> Result<Self, InvalidValue>
pub struct Role { .. }            // new(name, description, includes, grants); defined_in(source);
                                  // rule(&Grant) -> RuleId (research R6)
pub struct AdminIdentity { .. }   // new(name, display, roles, disabled)
pub enum ExtensionSelector { All, One(ExtensionId) }
pub struct PolicySet { .. }
impl PolicySet {
    pub fn new(roles, admins, systems, extensions) -> Result<Self, Vec<InvalidValue>>;
    pub fn roles(&self) -> impl Iterator<Item = &Role>;
    pub fn identity(&self, &IdentityId) -> Option<Member<'_>>; // roles and disabled flag
    pub fn fingerprint(&self, cedar: &[String]) -> PolicyFingerprint;
}
pub struct PolicyFingerprint(..);  // Display "sha256:<hex>"
pub enum Resource { Site, Item { kind: ItemKind, owner: IdentityId, status: Status } }
pub struct Question { pub identity: IdentityId, pub action: Action, pub resource: Resource }
pub struct RuleId(..);
pub enum Reason { Granted { rule: RuleId }, NotGranted, ForbiddenByPolicy { rule: RuleId },
                  Forbidden, Disabled, UnknownIdentity, WrongResource }
pub struct Decision { .. }        // new(question, reason, policy); question(), allowed(), reason(),
                                  // policy(): allowed is derived from the reason
```

## `application::policy`

```rust
pub const POLICY_DIRECTORY: &str = "policy";
pub static ROLES_SCHEMA: ..; pub static IDENTITIES_SCHEMA: ..;   // data, like SITE_SCHEMA
pub fn validate_policy_files(directory: &Path, files: &[SourceFile]) -> Result<PolicySet, Invalid>;

pub struct CedarSource { pub path: PathBuf, pub text: String }
pub enum EngineVerdict { Permit { rule: RuleId }, Forbid { rule: RuleId }, NoDecision }

/// Port: the evaluator. Static dispatch; the compiled form is the adapter's own type.
pub trait PolicyEngine {
    type Compiled;
    /// Translate the validated set and check the Cedar sources; problems carry positions.
    fn compile(&self, set: &PolicySet, cedar: &[CedarSource]) -> Result<Self::Compiled, Invalid>;
    /// Canonical forms of the Cedar sources' policies, for the fingerprint (research R9).
    fn canonical(&self, compiled: &Self::Compiled) -> Vec<String>;
    fn evaluate(&self, compiled: &Self::Compiled, set: &PolicySet, question: &Question) -> EngineVerdict;
}

pub struct LoadedPolicy<C> { pub set: PolicySet, pub compiled: C, pub fingerprint: PolicyFingerprint,
                             pub files: Vec<PathBuf> }
pub fn load_policy<F: ConfigurationFiles, E: PolicyEngine, M: Metrics>(
    files: &F, engine: &E, metrics: &M, repository: &Path) -> Result<LoadedPolicy<E::Compiled>, Invalid>;

/// Constitution invariants, then the engine (data-model.md, Decision flow).
pub fn authorize<E: PolicyEngine, M: Metrics>(
    engine: &E, metrics: &M, policy: &LoadedPolicy<E::Compiled>, question: Question) -> Decision;

pub fn default_roles() -> Vec<Role>;   // research R8; also rendered by `whisper init`
```

`application::configuration` gains `Position::at(text: &str, byte_offset: usize) -> Position` and
`ConfigurationFiles` gains:

```rust
fn list(&self, directory: &Path) -> Result<Vec<PathBuf>, ReadError>;   // sorted; NotFound if absent
fn read_text(&self, path: &Path, links: Links) -> Result<String, ReadError>;
```

Conformance additions: `list` of a missing directory is `NotFound`; it returns exactly the entries
written, sorted; `read_text` of a written file returns its text; `read_text` applies the link rule.

`application::telemetry::catalogue` gains `POLICY_LOAD_DURATION` and `POLICY_DECISIONS`.

`init` (feature 04) gains `NewSite::identities: Identities` (`Identities::starter(admin, display)`)
and `CreatedSite::policy`, and writes the policy files through two new `ConfigurationFiles`
methods, `write_roles(path, &[Role])` and `write_identities(path, &Identities)`, rolled back like
the other files. `domain`'s `InvalidValue` gains `DuplicateRole` and `DuplicateIdentity`, and
`Invalid` gains `summary(subject)`, the one-line count both validate commands print.

## `adapter-policy`

```rust
pub struct CedarEngine;            // impl PolicyEngine; type Compiled = CedarPolicies
pub struct CedarPolicies { .. }
pub fn cedar_schema() -> &'static str;   // generated from Action::ALL; published in docs/guide/policy.md
```

Tests: translation of every default role is valid Cedar; the role matrix (SC-001) evaluated
through `authorize`; Cedar file problems with positions; `forbid` overriding `permit`;
determining-rule order; property tests for order and formatting independence (SC-004);
the 1,000-identity timing test (SC-003); the `PolicyEngine` conformance suite.

## `adapter-config`

Implements `list`, `read_text`, `write_roles`, and `write_identities` (`render_roles`,
`render_identities` with a comment per role).

## `testkit`

```rust
pub mod fakes { pub struct FakePolicyEngine { .. } }   // evaluates grants directly, for use-case tests
pub mod conformance { pub mod policy_engine {
    pub fn check(engine: &impl PolicyEngine, set: &PolicySet) -> Result<(), String>;
} }
```

The suite checks, through the port only: a permit for a granted question, `NoDecision` for an
ungranted one, a rule id that names the deciding grant, and the same verdict on repeated
evaluation. It runs against `FakePolicyEngine` and `CedarEngine`.

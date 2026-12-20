//! Identities, roles, and the policy engine: the policy file schemas and their validation,
//! loading, the one authorization point, and the evaluator port (Principles V, IX, X;
//! specs/005-policy-engine).
//!
//! The constitution's rules on who may ever do what are enforced here and in `domain`, before any
//! evaluator is asked, so they hold whatever a policy says (research R5). Evaluation is the
//! [`PolicyEngine`] port; the Cedar adapter implements it.

mod authorize;
mod defaults;
mod load;
mod ports;
mod schema;
mod validate;

pub use authorize::authorize;
pub use defaults::{Identities, default_roles, default_signers};
pub use load::{LoadedPolicy, load_policy, load_policy_at};
pub use ports::{CedarSource, EngineVerdict, PolicyEngine};
pub use schema::{
    COMMON_SCHEMA, GRANTS_SCHEMA, IDENTITIES_SCHEMA, PUBLISHERS_SCHEMA, ROLES_SCHEMA,
    SIGNERS_SCHEMA,
};
pub use validate::validate_policy_files;

/// The directory of the site repository that holds the policy files.
pub const POLICY_DIRECTORY: &str = "policy";

/// The `kind` of a policy file that defines roles.
pub const ROLES_KIND: &str = "roles";

/// The `kind` of a policy file that defines identities.
pub const IDENTITIES_KIND: &str = "identities";

/// The `kind` of a policy file that says who may change which paths of the site repository.
pub const SIGNERS_KIND: &str = "signers";

/// The `kind` of a policy file that names the publishers whose extensions the site accepts.
pub const PUBLISHERS_KIND: &str = "publishers";

/// The file that publishers are best added to, in the policy directory. `whisper init` writes none.
pub const PUBLISHERS_FILE: &str = "publishers.toml";

/// The `kind` of a policy file that grants capabilities to extensions.
pub const GRANTS_KIND: &str = "grants";

/// The file that grants are best added to, in the policy directory. `whisper init` writes none.
pub const GRANTS_FILE: &str = "grants.toml";

/// The file of roles `whisper init` writes, in the policy directory.
pub const ROLES_FILE: &str = "roles.toml";

/// The file of identities `whisper init` writes, in the policy directory.
pub const IDENTITIES_FILE: &str = "identities.toml";

/// The file of signer rules `whisper init` writes, in the policy directory.
pub const SIGNERS_FILE: &str = "signers.toml";

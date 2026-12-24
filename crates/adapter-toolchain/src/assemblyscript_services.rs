//! The services that an `AssemblyScript` project calls: what `package.json` declares of them, and what tells
//! the plugin of the outcomes (specs/028-outbound-network contracts/sdk.md).

use std::fs;
use std::path::Path;

use application::extensions::ToolchainError;
use domain::service::{Services, WrittenKey, WrittenService, WrittenUser};

use crate::assemblyscript_events::InOrder;
use crate::declared::Calling;

/// The function that is told what came of each call.
pub const HANDLER: &str = "onOutcome";

/// `package.json`, as far as it is about services.
#[derive(Debug, Default, serde::Deserialize)]
struct Package {
    #[serde(default)]
    whispercms: Ours,
}

/// Its `whispercms`.
#[derive(Debug, Default, serde::Deserialize)]
struct Ours {
    #[serde(default)]
    services: InOrder<Own>,
}

/// What is said of a service.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    description: Option<String>,
    key: Option<Key>,
    #[serde(default)]
    wait: bool,
}

/// What is said of its key.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Key {
    bearer: Option<String>,
    header: Option<String>,
    user: Option<String>,
    secret: Option<String>,
}

impl Own {
    /// The same, as it is checked.
    fn written(&self) -> WrittenService<'_> {
        WrittenService {
            description: self.description.as_deref(),
            key: self.key.as_ref().map(|key| WrittenKey {
                bearer: key.bearer.as_deref(),
                header: key.header.as_deref(),
                user: key.user.as_deref().map(WrittenUser),
                secret: key.secret.as_deref(),
            }),
            waits: self.wait,
        }
    }
}

fn refused(reason: String) -> ToolchainError {
    ToolchainError::Refused { reason }
}

/// The services that the project at `project`, a plugin or not, declares.
pub fn read(project: &Path, plugin: bool) -> Result<Services, ToolchainError> {
    // It was read before, and is JSON; what is wrong is what it says of services.
    let text = fs::read(project.join("package.json")).unwrap_or_default();
    let package: Package = serde_json::from_slice(&text).map_err(|error| {
        refused(format!(
            "`whispercms.services` of `package.json` must give each host an object, such as `{{ \
             \"api.mail.example\": {{ \"key\": {{ \"bearer\": \"mail\" }} }} }}`: {error}"
        ))
    })?;
    let all = package.whispercms.services.0;
    if !all.is_empty() && !plugin {
        return Err(refused(
            "`package.json` has `whispercms.services`, which only plugins have; delete it"
                .to_owned(),
        ));
    }
    let mut calling = Calling::default();
    for (host, own) in &all {
        calling.add(host, &own.written()).map_err(refused)?;
    }
    calling.all().map_err(refused)
}

/// What is wrong when the entry file exports only `exports`, if the plugin calls `services` and is not
/// told of the outcomes.
pub fn untold(services: &Services, exports: &[String]) -> Option<String> {
    let told = services.is_empty() || exports.iter().any(|name| name == HANDLER);
    (!told).then(|| {
        format!(
            "`whispercms.services` of `package.json` has services, and nothing is told what came of the \
             calls; export `{HANDLER}(outcome: Outcome): void` from `assembly/index.ts`"
        )
    })
}

/// The part of the generated entry that tells the function, if the plugin calls `services`.
pub fn entry(services: &Services) -> Option<String> {
    (!services.is_empty()).then(|| {
        format!(
            "\nimport {{ outcome }} from \"@whispercms/sdk/entry\";\n\n\
             export function whispercms_outcome(number: i32, length: i32): void {{\n  \
             outcome(number, length, plugin.{HANDLER});\n}}\n"
        )
    })
}

//! The endpoints of an `AssemblyScript` project: what `package.json` declares of them, and what calls the
//! functions that answer at them (specs/027-plugin-endpoints contracts/sdk.md).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use application::extensions::ToolchainError;
use domain::endpoint::{Endpoints, WrittenEndpoint, WrittenProof};
use domain::extension::{EventName, HostInterface};

use crate::assemblyscript::{START, export};
use crate::assemblyscript_events::{InOrder, capitalized, reserved};
use crate::assemblyscript_services::HANDLER;
use crate::declared::Serving;

/// `package.json`, as far as it is about endpoints.
#[derive(Debug, Default, serde::Deserialize)]
struct Package {
    #[serde(default)]
    whispercms: Ours,
}

/// Its `whispercms`.
#[derive(Debug, Default, serde::Deserialize)]
struct Ours {
    #[serde(default)]
    endpoints: InOrder<Own>,
}

/// What is said of an endpoint.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    method: Option<String>,
    path: Option<String>,
    description: Option<String>,
    #[serde(default)]
    headers: Vec<String>,
    largest_message: Option<i64>,
    proof: Option<Proof>,
}

/// What is said of its proof.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    signature: Option<String>,
    token: Option<String>,
    secret: Option<String>,
}

impl Own {
    /// The same, as it is checked.
    fn written(&self) -> WrittenEndpoint<'_> {
        WrittenEndpoint {
            method: self.method.as_deref(),
            path: self.path.as_deref(),
            description: self.description.as_deref(),
            headers: self.headers.iter().map(String::as_str).collect(),
            largest_message: self.largest_message,
            proof: self.proof.as_ref().map(|proof| WrittenProof {
                signature: proof.signature.as_deref(),
                token: proof.token.as_deref(),
                secret: proof.secret.as_deref(),
            }),
        }
    }
}

/// The endpoints that a project declares.
#[derive(Debug, Default)]
pub struct Served {
    /// What the manifest says.
    pub declared: Endpoints,
    /// The function of each, in the order of their numbers.
    functions: Vec<String>,
}

fn refused(reason: String) -> ToolchainError {
    ToolchainError::Refused { reason }
}

/// The name of the function of the endpoint `name`: the same in lowerCamelCase.
fn function(name: &str) -> String {
    let mut parts = name.split('-');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |name, part| name + &capitalized(part))
}

impl Served {
    /// What the project at `project`, a plugin or not, declares; `handlers` are the functions that handle
    /// the events of other plugins.
    pub fn read(
        project: &Path,
        plugin: bool,
        handlers: impl Iterator<Item = String>,
    ) -> Result<Self, ToolchainError> {
        // It was read before, and is JSON; what is wrong is what it says of endpoints.
        let text = fs::read(project.join("package.json")).unwrap_or_default();
        let package: Package = serde_json::from_slice(&text).map_err(|error| {
            refused(format!(
                "`whispercms.endpoints` of `package.json` must give each endpoint an object with its \
                 `method` and `path`, such as `{{ \"order-paid\": {{ \"method\": \"POST\", \"path\": \
                 \"orders/{{number}}/paid\" }} }}`: {error}"
            ))
        })?;
        let all = package.whispercms.endpoints.0;
        if !all.is_empty() && !plugin {
            return Err(refused(
                "`package.json` has `whispercms.endpoints`, which only plugins have; delete it"
                    .to_owned(),
            ));
        }
        let mut serving = Serving::default();
        for (name, own) in &all {
            serving.add(name, &own.written()).map_err(refused)?;
        }
        let declared = serving.all().map_err(refused)?;
        let names = declared.all().keys();
        let functions: Vec<String> = names.clone().map(|name| function(name.as_str())).collect();
        let events = EventName::ALL.iter().map(|event| export(*event));
        let others = [START, HANDLER, HostInterface::MEMORY].map(str::to_owned);
        let mut taken: BTreeMap<String, String> = events
            .chain(others)
            .map(|name| (name, "which has another meaning".to_owned()))
            .chain(
                handlers.map(|name| (name, "which handles an event of another plugin".to_owned())),
            )
            .collect();
        let misnamed = names.zip(&functions).filter_map(|(name, function)| {
            let why = if reserved(function) {
                Some("which AssemblyScript reserves".to_owned())
            } else {
                let also = format!("which answers at the endpoint `{name}` too");
                taken.insert(function.clone(), also)
            };
            why.map(|why| {
                format!(
                    "the endpoint `{name}` of `package.json` would be answered by the function `{function}`, \
                     {why}; give the endpoint another name"
                )
            })
        });
        let misnamed: Vec<_> = misnamed.collect();
        if misnamed.is_empty() {
            Ok(Self {
                declared,
                functions,
            })
        } else {
            Err(refused(misnamed.join("\n")))
        }
    }

    /// Whether `function` answers at an endpoint.
    pub fn answers(&self, function: &str) -> bool {
        self.functions.iter().any(|one| one == function)
    }

    /// What is wrong when the entry file exports only `exports`: a message for each endpoint without a
    /// function.
    pub fn unanswered(&self, exports: &[String]) -> impl Iterator<Item = String> {
        let all = self.declared.all().keys().zip(&self.functions);
        let without = all.filter(|(_, function)| !exports.contains(function));
        without.map(|(name, function)| {
            format!(
                "`{name}` of `whispercms.endpoints` of `package.json` has no function; export \
                 `{function}(request: EndpointRequest): Answer` from `assembly/index.ts`, or delete it"
            )
        })
    }

    /// The part of the generated entry that calls the functions, if there are any.
    pub fn entry(&self) -> Option<String> {
        let functions = self.functions.iter();
        let functions: Vec<_> = functions
            .map(|name| format!("  plugin.{name},\n"))
            .collect();
        (!functions.is_empty()).then(|| {
            format!(
                "\nimport {{ EndpointHandler, endpoint }} from \"@whispercms/sdk/entry\";\n\n\
                 const endpoints: EndpointHandler[] = [\n{}];\n\n\
                 export function whispercms_endpoint(number: i32, length: i32): void {{\n  \
                 endpoint(number, length, endpoints);\n}}\n",
                functions.concat()
            )
        })
    }
}

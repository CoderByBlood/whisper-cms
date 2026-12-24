//! What a manifest says of a plugin's endpoints (specs/027-plugin-endpoints
//! contracts/configuration.md, *Manifest*).

use std::collections::BTreeMap;

use domain::endpoint::{
    Conflict, Endpoint, EndpointName, Endpoints, WrittenEndpoint, WrittenProof,
};
use domain::extension::{Capability, ExtensionKind, Requests};
use domain::policy::ExtensionId;

use super::tables::{Entries, Paired};
use crate::configuration::walk::{Leaf, Walk, take};
use crate::configuration::{Field, FieldKind, Position, Problem, ProblemCode, Value};

/// The settings of an endpoint of a plugin, an `[endpoints.<name>]` table of its manifest.
pub const ENDPOINTS_SCHEMA: &[Field] = &[
    Field {
        name: "method",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "`GET`, which also answers `HEAD`, or `POST`.",
    },
    Field {
        name: "path",
        kind: FieldKind::String,
        required: true,
        default: None,
        summary: "The address below the plugin's own place, 1 to 8 segments such as `orders/{number}/paid`.",
    },
    Field {
        name: "description",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What it is for, on one line of at most 500 characters.",
    },
    Field {
        name: "headers",
        kind: FieldKind::StringArray,
        required: false,
        default: None,
        summary: "The headers of a request that the handler gets, at most 20.",
    },
    Field {
        name: "largest_message",
        kind: FieldKind::Integer,
        required: false,
        default: Some("65536"),
        summary: "The most bytes of a message, at most 1048576; `POST` only.",
    },
    Field {
        name: "proof.signature",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "How the service signs: `github`, `stripe`, `shopify`, `slack`, or `standard-webhooks`; `POST` only.",
    },
    Field {
        name: "proof.token",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "The header that has the secret itself, instead of a signature.",
    },
    Field {
        name: "proof.secret",
        kind: FieldKind::String,
        required: false,
        default: None,
        summary: "What the plugin calls the secret; every proof needs one.",
    },
];

const ENTRIES: Entries = Entries {
    schema: ENDPOINTS_SCHEMA,
    code: ProblemCode::Endpoint,
    needs: "`method` and `path`",
    help: "write the endpoint as in `[endpoints.order-paid]`, with `method = \"POST\"` and `path = \
           \"orders/{number}/paid\"`",
};

const PAIRED: Paired = Paired {
    capability: Capability::ServeEndpoints,
    table: "endpoints",
    one: "endpoint",
    example: "declare each endpoint, as in `[endpoints.order-paid]`",
    code: ProblemCode::Endpoint,
};

/// The endpoints that the manifest that `walk` reads declares, of the extension `own` of `kind` that
/// requests `requests`, if these could be read; nothing if any has a problem.
pub(super) fn endpoints(
    walk: &Walk<'_>,
    kind: Option<ExtensionKind>,
    own: Option<&ExtensionId>,
    requests: Option<&Requests>,
    problems: &mut Vec<Problem>,
) -> Option<Endpoints> {
    let leaf = walk.leaf("endpoints");
    let declared = leaf.map_or(Ok(Endpoints::default()), |leaf| declared(leaf, kind, own));
    let declared = take(Some(declared), problems);
    let both = requests.zip(declared.as_ref());
    problems.extend(
        both.and_then(|(requests, endpoints)| {
            PAIRED.unmatched(walk, requests, endpoints.is_empty())
        }),
    );
    declared
}

/// The endpoints that the table `leaf` declares, each alone and all together.
fn declared(
    leaf: &Leaf<'_>,
    kind: Option<ExtensionKind>,
    own: Option<&ExtensionId>,
) -> Result<Endpoints, Vec<Problem>> {
    let found = ENTRIES.read(leaf, kind, |setting, key, walk, problems| {
        let name = ENTRIES.name(leaf, setting, key, EndpointName::new(&key.name), problems);
        let endpoint = endpoint(walk, problems);
        name.zip(endpoint)
            .map(|(name, endpoint)| (name, (endpoint, key.position)))
    })?;
    let mut places = BTreeMap::new();
    let mut endpoints = BTreeMap::new();
    for (name, (endpoint, position)) in found {
        places.insert(name.clone(), position);
        endpoints.insert(name, endpoint);
    }
    // A name in the message is of an endpoint, whose place is known.
    let at = |name: &EndpointName, part: &str, message: String| {
        let place = places.get(name).copied().unwrap_or(leaf.node.position);
        let setting = format!("{}.\"{name}\"{part}", leaf.setting);
        ENTRIES
            .problem(leaf, message, None)
            .at(place)
            .setting(setting)
    };
    let endpoints = Endpoints::new(endpoints).map_err(|conflicts| -> Vec<Problem> {
        let conflicts = conflicts.iter();
        conflicts
            .map(|conflict| match conflict {
                Conflict::TooMany => ENTRIES.problem(leaf, conflict.to_string(), None),
                Conflict::Overlap { name, .. } => at(name, ".path", conflict.to_string()),
            })
            .collect()
    })?;
    // The full name of a secret has that of the plugin, and may be too long only with it.
    let secrets = own.map_or(Ok(()), |own| endpoints.secrets(own).map(drop));
    secrets.map_err(|(name, error)| {
        let message = format!(
            "the full name of the secret of the endpoint `{name}`, which has the plugin's name in it, \
             {error}"
        );
        vec![at(&name, ".proof", message)]
    })?;
    Ok(endpoints)
}

/// The endpoint that `walk` reads, unless `problems` has or gets one of it.
fn endpoint(walk: &Walk<'_>, problems: &mut Vec<Problem>) -> Option<Endpoint> {
    let mut text = |setting: &str| {
        let leaf = walk.leaf(setting)?;
        take(Some(leaf.string()), problems)
    };
    let [method, path, description] = ["method", "path", "description"].map(&mut text);
    let [signature, token, secret] =
        ["proof.signature", "proof.token", "proof.secret"].map(&mut text);
    let headers = walk.leaf("headers").map(texts);
    let headers = take(headers, problems).unwrap_or_default();
    let largest_message = walk.leaf("largest_message").map(Leaf::integer);
    let largest_message = take(largest_message, problems);
    let place = walk.table_at("proof");
    let proof = place.map(|_| WrittenProof {
        signature,
        token,
        secret,
    });
    let written = WrittenEndpoint {
        method,
        path,
        description,
        headers,
        largest_message,
        proof,
    };
    let told: Vec<_> = problems
        .iter()
        .filter_map(|one| one.setting.clone())
        .collect();
    let is_told = |setting: &str| {
        let part = format!("{setting}.");
        told.iter()
            .any(|one| one == setting || one.starts_with(&part))
    };
    Endpoint::read(&written)
        .map_err(|wrong| {
            // What is missing, or no text, has a problem already.
            let more = wrong.iter().filter(|problem| !is_told(problem.at.as_str()));
            problems.extend(more.map(|problem| {
                let setting = problem.at.as_str();
                let place: Option<Position> =
                    walk.leaf(setting).map(|leaf| leaf.node.position).or(place);
                let found =
                    Problem::new(ProblemCode::Endpoint, walk.file_path(), problem.to_string())
                        .setting(setting);
                place.map_or(found.clone(), |place| found.at(place))
            }));
        })
        .ok()
}

/// The texts of the list `leaf`.
fn texts<'a>(leaf: &'a Leaf<'_>) -> Result<Vec<&'a str>, Vec<Problem>> {
    let Value::Array(elements) = &leaf.node.value else {
        return Err(vec![leaf.wrong_type(&leaf.node.value)]);
    };
    let texts = elements.iter().map(|element| match &element.value {
        Value::String(text) => Ok(text.as_str()),
        other => Err(vec![leaf.wrong_type(other).at(element.position)]),
    });
    texts.collect()
}

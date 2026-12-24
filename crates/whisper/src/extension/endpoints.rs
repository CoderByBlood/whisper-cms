//! How reports show the endpoints of plugins (specs/027-plugin-endpoints contracts/configuration.md,
//! *Reports*).

use domain::endpoint::{Endpoint, EndpointChange, EndpointMethod, EndpointName, EndpointTable};
use domain::endpoint::{Endpoints, SeenHeader};
use domain::extension::{Manifest, ShownText};
use domain::policy::ExtensionId;
use domain::proof::{ProofKind, ProofNeed};
use domain::secrets::SecretName;
use serde_json::{Value, json};

/// The endpoints of `manifest`, on the site at `origin` if one is known, as lines for people. Nothing
/// for one that has none.
pub fn lines_of(manifest: &Manifest, origin: Option<&str>) -> String {
    let lines = lines(manifest.id(), &manifest.endpoints, origin, |_| "");
    if lines.is_empty() {
        lines
    } else {
        format!("endpoints\n{lines}")
    }
}

/// The `endpoints` of the plugin `id`, each with what `state` says after the proof that it needs.
pub fn lines(
    id: &ExtensionId,
    endpoints: &Endpoints,
    origin: Option<&str>,
    state: impl Fn(&EndpointName) -> &'static str,
) -> String {
    let all = endpoints.all().iter().map(|(name, endpoint)| {
        let methods = endpoint.method().answers().join(", ");
        let address = address(id, endpoint, origin);
        let meaning = endpoint.description().map(ShownText::as_str);
        let meaning = meaning.map_or_default(|text| format!("    {text}\n"));
        let seen: Vec<_> = endpoint.headers().iter().map(SeenHeader::as_str).collect();
        let seen = if seen.is_empty() {
            String::new()
        } else {
            format!("    sees the headers {}\n", seen.join(", "))
        };
        let most = if endpoint.method() == EndpointMethod::Post {
            format!("    messages of up to {} bytes\n", endpoint.limit().bytes())
        } else {
            String::new()
        };
        let proof = match endpoint.proof() {
            None => "anybody can send messages to it".to_owned(),
            Some(need) => proof(id, need) + state(name),
        };
        format!("  {name}  {methods} {address}\n{meaning}{seen}{most}    {proof}\n")
    });
    all.collect::<Vec<_>>().concat()
}

/// The endpoints of `manifest` as docs/schemas/extension-report.schema.json describes them.
pub fn json_of(manifest: &Manifest, origin: Option<&str>) -> Value {
    let all = manifest.endpoints.all().iter();
    all.map(|(name, endpoint)| json(manifest.id(), (name, endpoint), origin))
        .collect()
}

/// One of them, of the plugin `id`.
pub fn json(
    id: &ExtensionId,
    (name, endpoint): (&EndpointName, &Endpoint),
    origin: Option<&str>,
) -> Value {
    let proof = endpoint.proof().map(|need| {
        let (form, header) = match &need.by {
            ProofKind::Signature(form) => (Some(form.as_str()), None),
            ProofKind::Token(header) => (None, Some(header.as_str())),
        };
        json!({ "signature": form, "token": header, "secret": secret(id, need) })
    });
    let headers = endpoint.headers().iter().map(SeenHeader::as_str);
    json!({
        "name": name.as_str(),
        "methods": endpoint.method().answers(),
        "address": address(id, endpoint, origin),
        "description": endpoint.description().map(ShownText::as_str),
        "headers": headers.collect::<Vec<_>>(),
        "largest_message": endpoint.limit().bytes(),
        "proof": proof,
    })
}

/// How the endpoints of a new version differ from those before, a line for each. Nothing if they do
/// not.
pub fn changes(changes: &[(EndpointName, EndpointChange)]) -> String {
    let lines = changes
        .iter()
        .map(|(name, change)| format!("  {name}  {}\n", change.as_str()));
    let lines: Vec<_> = lines.collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("changed endpoints\n{}", lines.concat())
    }
}

/// Where the `endpoint` of the plugin `id` is.
fn address(id: &ExtensionId, endpoint: &Endpoint, origin: Option<&str>) -> String {
    let path = EndpointTable::address(id, endpoint);
    format!("{}{path}", origin.unwrap_or_default())
}

/// The full name of the secret that the plugin `id` needs for a proof. One that is too long was refused
/// with the package.
fn secret(id: &ExtensionId, need: &ProofNeed) -> Option<String> {
    let name = SecretName::of_plugin(id, &need.secret).ok();
    name.map(|name| name.as_str().to_owned())
}

/// The proof that an endpoint of the plugin `id` needs.
fn proof(id: &ExtensionId, need: &ProofNeed) -> String {
    let secret = secret(id, need).unwrap_or_default();
    match &need.by {
        ProofKind::Signature(form) => {
            format!("needs a signature of the form `{form}`, made with the secret `{secret}`")
        }
        ProofKind::Token(header) => {
            let header = header.as_str();
            format!("needs the secret `{secret}` as a token in the header `{header}`")
        }
    }
}

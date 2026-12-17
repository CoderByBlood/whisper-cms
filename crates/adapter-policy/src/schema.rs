//! The Cedar schema, generated from the action catalogue (research R6).

use std::fmt::Write as _;

use domain::policy::{Action, IdentityKind, Scope};

/// The Cedar namespace of every WhisperCMS entity and action.
pub const NAMESPACE: &str = "Whisper";

/// The Cedar entity type of identities of `kind`.
#[must_use]
pub const fn entity_type(kind: IdentityKind) -> &'static str {
    match kind {
        IdentityKind::Admin => "Admin",
        IdentityKind::System => "System",
        IdentityKind::Extension => "Extension",
    }
}

/// The Cedar schema policies are checked against: roles, which may include roles; the three
/// kinds of identity, members of roles, each with its identifier as `id` (such as `admin:ana`);
/// the site; and one action per entry of the catalogue, which only the kinds of identity it
/// allows can perform. Item actions carry the item in `context.item`, with its `kind`, `owner`
/// (an identifier), and `status`; path actions carry the path in `context.path`.
///
/// ```
/// let schema = adapter_policy::cedar_schema();
/// assert!(schema.contains(r#"action "policy.change" appliesTo"#));
/// ```
#[must_use]
pub fn cedar_schema() -> String {
    let mut text = format!(
        "namespace {NAMESPACE} {{\n  entity Role in [Role];\n  entity Admin in [Role] {{ id: \
         String }};\n  entity System in [Role] {{ id: String }};\n  entity Extension in [Role] {{ \
         id: String }};\n  entity Site;\n  type Item = {{ kind: String, owner: String, status: \
         String }};\n"
    );
    for action in Action::ALL {
        let principals: Vec<&str> = action
            .allowed_kinds()
            .iter()
            .map(|kind| entity_type(*kind))
            .collect();
        let context = match action.scope() {
            Scope::Item => "{ item: Item }",
            Scope::Path => "{ path: String }",
            Scope::Site => "{}",
        };
        let _ = writeln!(
            text,
            "  action \"{action}\" appliesTo {{ principal: [{}], resource: [Site], context: \
             {context} }};",
            principals.join(", ")
        );
    }
    text.push_str("}\n");
    text
}

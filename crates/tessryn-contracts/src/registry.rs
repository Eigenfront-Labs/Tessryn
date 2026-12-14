use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{ContractError, Envelope, parse_envelope};

/// Every code [`Registry::validate`] can return.
pub const REGISTRY_CODES: &[&str] = &[
    "registry.invalid-id",
    "registry.duplicate-component",
    "registry.duplicate-member",
    "registry.missing-summary",
    "registry.bad-default",
    "registry.bad-event-name",
];

/// What kind of value a prop holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropKind {
    /// Text.
    Text,
    /// True or false.
    Bool,
    /// A number, such as a length in logical units.
    Number,
    /// A whole number.
    Integer,
    /// An sRGB colour as `#rrggbbaa`.
    Color,
}

/// How settled a component's API is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stability {
    /// May change in any release.
    Experimental,
    /// Covered by SemVer.
    Stable,
    /// Will be removed.
    Deprecated,
}

/// One prop of a component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropContract {
    /// Field name.
    pub name: String,
    /// Value kind.
    pub kind: PropKind,
    /// Whether the constructor requires it. Required props have no default.
    pub required: bool,
    /// The default of an optional prop, matching `kind`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    /// What it does.
    pub summary: String,
}

/// One event of a component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventContract {
    /// Field name, starting with `on_`.
    pub name: String,
    /// The payload type, such as `()` or `bool`.
    pub payload: String,
    /// When it fires.
    pub summary: String,
}

/// One public component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentContract {
    /// Stable ID, such as `tessryn.widgets.Button`.
    pub id: String,
    /// The Rust type name.
    pub name: String,
    /// What it is.
    pub summary: String,
    /// Its accessibility role, such as `button`, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// How settled the API is.
    pub stability: Stability,
    /// The SDK version that added it.
    pub since: String,
    /// Targets it supports. A target not listed is unsupported.
    pub platforms: Vec<String>,
    /// Props, required first.
    pub props: Vec<PropContract>,
    /// Events.
    pub events: Vec<EventContract>,
}

/// The component registry of one SDK build (PRD §18.2): which build it describes and
/// every public component in it. It travels as the `data` of an [`Envelope`], whose
/// `sdk_revision` and `target` name the source revision and target it was built for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Registry {
    /// The SDK package version.
    pub sdk_version: String,
    /// Cargo features enabled in the build.
    pub features: Vec<String>,
    /// Public components, sorted by ID.
    pub components: Vec<ComponentContract>,
}

fn invalid(code: &'static str, message: String) -> ContractError {
    debug_assert!(REGISTRY_CODES.contains(&code));
    ContractError::InvalidRegistry { code, message }
}

/// IDs are a lowercase dotted namespace and a type name: `tessryn.widgets.Button`.
fn valid_id(id: &str) -> bool {
    let mut parts: Vec<&str> = id.split('.').collect();
    let Some(name) = parts.pop() else {
        return false;
    };
    parts.len() >= 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
        && name.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn default_matches(kind: PropKind, v: &serde_json::Value) -> bool {
    match kind {
        PropKind::Text => v.is_string(),
        PropKind::Bool => v.is_boolean(),
        PropKind::Number => v.is_number(),
        PropKind::Integer => v.is_i64() || v.is_u64(),
        PropKind::Color => v.as_str().is_some_and(|s| {
            s.len() == 9
                && s.starts_with('#')
                && s[1..]
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }),
    }
}

impl Registry {
    /// Checks the registry's rules. Producers run this before export, and readers run it
    /// on import, so both sides agree on what a valid registry is.
    ///
    /// - IDs look like `tessryn.widgets.Button` and are unique.
    /// - Components, props and events all have a summary: missing documentation for an
    ///   advertised component is an error, not an empty field.
    /// - Prop and event names are unique within a component; events start with `on_`.
    /// - Required props have no default; optional props have one that matches their kind.
    pub fn validate(&self) -> Result<(), ContractError> {
        let mut ids = HashSet::new();
        for c in &self.components {
            if !valid_id(&c.id) {
                return Err(invalid(
                    "registry.invalid-id",
                    format!(
                        "component id {:?} should look like \"tessryn.widgets.Button\"",
                        c.id
                    ),
                ));
            }
            if !ids.insert(&c.id) {
                return Err(invalid(
                    "registry.duplicate-component",
                    format!("component {} is listed twice", c.id),
                ));
            }
            if c.summary.trim().is_empty() {
                return Err(invalid(
                    "registry.missing-summary",
                    format!("component {} has no summary; add a doc comment", c.id),
                ));
            }
            let mut names = HashSet::new();
            for p in &c.props {
                if !names.insert(p.name.as_str()) {
                    return Err(invalid(
                        "registry.duplicate-member",
                        format!("{} declares `{}` twice", c.id, p.name),
                    ));
                }
                if p.summary.trim().is_empty() {
                    return Err(invalid(
                        "registry.missing-summary",
                        format!("prop {}.{} has no summary; add a doc comment", c.id, p.name),
                    ));
                }
                let ok = match (&p.default, p.required) {
                    (None, true) => true,
                    (Some(v), false) => default_matches(p.kind, v),
                    _ => false,
                };
                if !ok {
                    return Err(invalid(
                        "registry.bad-default",
                        format!(
                            "prop {}.{}: required props have no default, and optional props need a {:?} default",
                            c.id, p.name, p.kind
                        ),
                    ));
                }
            }
            for e in &c.events {
                if !names.insert(e.name.as_str()) {
                    return Err(invalid(
                        "registry.duplicate-member",
                        format!("{} declares `{}` twice", c.id, e.name),
                    ));
                }
                if !e.name.starts_with("on_") {
                    return Err(invalid(
                        "registry.bad-event-name",
                        format!("event {}.{} should start with `on_`", c.id, e.name),
                    ));
                }
                if e.summary.trim().is_empty() {
                    return Err(invalid(
                        "registry.missing-summary",
                        format!(
                            "event {}.{} has no summary; add a doc comment",
                            c.id, e.name
                        ),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Parses a registry reply: the envelope is checked first, then the registry rules.
pub fn parse_registry(json: &str) -> Result<Envelope<Registry>, ContractError> {
    let envelope: Envelope<Registry> = parse_envelope(json)?;
    envelope.data.validate()?;
    Ok(envelope)
}

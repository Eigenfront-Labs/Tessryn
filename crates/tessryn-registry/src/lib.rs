//! The component registry and diagnostic catalogue (PRD §18.2–18.3, gate M6).
//!
//! This crate belongs to the development plane: apps never link it. It reads the typed
//! descriptors that [`tessryn_core::component!`] generates from compiled declarations,
//! converts them to the versioned [`Registry`] contract and checks the registry's rules,
//! so the exported registry can only describe code that compiled. It also collects every
//! crate's `DIAGNOSTICS` list into one catalogue and renders `docs/diagnostics.md`.

#![warn(missing_docs)]

use tessryn_contracts::{
    ComponentContract, ContractError, Envelope, EventContract, PropContract, PropKind, Registry,
    Stability,
};
use tessryn_core::component::{self, ComponentDescriptor, PropValue};
use tessryn_types::DiagnosticDoc;

/// The SDK version the registry describes.
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");

fn kind(k: component::PropKind) -> PropKind {
    match k {
        component::PropKind::Text => PropKind::Text,
        component::PropKind::Bool => PropKind::Bool,
        component::PropKind::Number => PropKind::Number,
        component::PropKind::Integer => PropKind::Integer,
        component::PropKind::Color => PropKind::Color,
    }
}

fn value(v: &PropValue) -> serde_json::Value {
    match v {
        PropValue::Text(s) | PropValue::Color(s) => s.clone().into(),
        PropValue::Bool(b) => (*b).into(),
        PropValue::Number(n) => {
            serde_json::Number::from_f64(*n).map_or(serde_json::Value::Null, Into::into)
        }
        PropValue::Integer(i) => (*i).into(),
    }
}

/// Converts a compiled descriptor to its registry contract.
pub fn to_contract(d: &ComponentDescriptor) -> ComponentContract {
    ComponentContract {
        id: d.id.to_owned(),
        name: d.name.to_owned(),
        summary: d.summary.clone(),
        role: d.role.map(|r| r.as_str().to_owned()),
        stability: match d.stability {
            component::Stability::Experimental => Stability::Experimental,
            component::Stability::Stable => Stability::Stable,
            component::Stability::Deprecated => Stability::Deprecated,
        },
        since: d.since.to_owned(),
        platforms: d.platforms.iter().map(|p| p.as_str().to_owned()).collect(),
        props: d
            .props
            .iter()
            .map(|p| PropContract {
                name: p.name.to_owned(),
                kind: kind(p.kind),
                required: p.required,
                default: p.default.as_ref().map(value),
                summary: p.summary.clone(),
            })
            .collect(),
        events: d
            .events
            .iter()
            .map(|e| EventContract {
                name: e.name.to_owned(),
                payload: e.payload.to_owned(),
                summary: e.summary.clone(),
            })
            .collect(),
    }
}

/// Builds and validates a registry from compiled descriptors, sorted by ID.
pub fn build_registry(
    components: &[fn() -> ComponentDescriptor],
    features: &[&str],
) -> Result<Registry, ContractError> {
    let mut contracts: Vec<ComponentContract> =
        components.iter().map(|f| to_contract(&f())).collect();
    contracts.sort_by(|a, b| a.id.cmp(&b.id));
    let registry = Registry {
        sdk_version: SDK_VERSION.to_owned(),
        features: features.iter().map(|f| (*f).to_owned()).collect(),
        components: contracts,
    };
    registry.validate()?;
    Ok(registry)
}

/// The registry of this SDK build's public components, in an envelope naming the source
/// revision and target, or an error envelope explaining why it is invalid.
pub fn registry_reply(
    request_id: &str,
    revision: &str,
    target: &str,
) -> Envelope<serde_json::Value> {
    match build_registry(&component::public_components(), &[]) {
        Ok(registry) => {
            let data = serde_json::to_value(registry).expect("registry serializes");
            let mut e = Envelope::ok(request_id, revision, target, data);
            e.capabilities = vec!["registry".into()];
            e
        }
        Err(err) => {
            let mut e = Envelope::ok(request_id, revision, target, serde_json::Value::Null);
            e.status = tessryn_contracts::Status::Error;
            e.diagnostics.push(err.to_diagnostic());
            e
        }
    }
}

/// Every documented diagnostic code in the SDK, sorted by code.
pub fn diagnostic_catalog() -> Vec<DiagnosticDoc> {
    let mut all: Vec<DiagnosticDoc> = [
        tessryn_core::DIAGNOSTICS,
        tessryn_core::layout::DIAGNOSTICS,
        tessryn_core::scene::DIAGNOSTICS,
        tessryn_core::semantics::DIAGNOSTICS,
        tessryn_contracts::DIAGNOSTICS,
        tessryn_inspector::DIAGNOSTICS,
        tessryn_test::DIAGNOSTICS,
    ]
    .concat();
    all.sort_by_key(|d| d.code);
    all
}

/// Renders the catalogue as the Markdown in `docs/diagnostics.md`.
pub fn diagnostics_markdown(docs: &[DiagnosticDoc]) -> String {
    let mut out = String::from(
        "# Diagnostic codes\n\n\
         <!-- Generated by `cargo run -p tessryn-registry -- diagnostics --markdown`. Do not edit by hand: \
         the tessryn-registry tests fail when this file and the code disagree. -->\n\n\
         Tools match on the code, which never changes meaning once released. Messages may change between \
         releases. Compiler errors from the Cargo adapter appear as `rustc.<code>` (such as `rustc.e0308`) \
         and Clippy lints as `clippy.<lint>`.\n",
    );
    let mut namespace = "";
    for d in docs {
        let ns = d.code.split('.').next().unwrap_or_default();
        if ns != namespace {
            namespace = ns;
            out.push_str(&format!("\n## `{ns}`\n\n| Code | Level | What happened | How to fix it |\n|---|---|---|---|\n"));
        }
        out.push_str(&format!(
            "| `{}` | {} | {} | {} |\n",
            d.code,
            d.level.as_str(),
            d.summary,
            d.fix
        ));
    }
    out
}

/// The catalogue as JSON, in an envelope.
pub fn diagnostics_reply(
    request_id: &str,
    revision: &str,
    target: &str,
) -> Envelope<serde_json::Value> {
    let docs: Vec<serde_json::Value> = diagnostic_catalog()
        .iter()
        .map(|d| serde_json::json!({ "code": d.code, "level": d.level.as_str(), "summary": d.summary, "fix": d.fix }))
        .collect();
    let mut e = Envelope::ok(
        request_id,
        revision,
        target,
        serde_json::json!({ "diagnostics": docs }),
    );
    e.capabilities = vec!["diagnostics".into()];
    e
}

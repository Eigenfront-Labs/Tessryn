use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{ContractError, Envelope, parse_envelope};

/// Every code [`InspectorPage::validate`] can return.
pub const SNAPSHOT_CODES: &[&str] = &[
    "snapshot.value-without-capability",
    "snapshot.unredacted-sensitive",
    "snapshot.duplicate-node",
    "snapshot.cursor-mismatch",
];

/// Shown in place of a sensitive node's label and value.
pub const REDACTED: &str = "[redacted]";

/// What an inspection session may see. Sessions are read-only: no capability allows
/// writing state, running code or changing the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InspectCapability {
    /// Node identity, kind and parent/child structure.
    Tree,
    /// Laid-out bounds.
    Geometry,
    /// Roles, labels, states, test IDs and actions.
    Semantics,
    /// Phase work counters of the last frame.
    Counters,
    /// Field values and text keys, which can hold user data. Off by default; sensitive
    /// nodes stay redacted even with it.
    Values,
}

/// A rectangle in logical units.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectInfo {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// A node's key. Its value is present only with [`InspectCapability::Values`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyInfo {
    /// `int` or `text`.
    pub kind: String,
    /// The key itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// A node's semantics as a tool may see them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticsInfo {
    /// Role, such as `checkbox`.
    pub role: String,
    /// Label; [`REDACTED`] for sensitive nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Value; present only with [`InspectCapability::Values`], and [`REDACTED`] for
    /// sensitive nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Checked state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// Whether it is disabled.
    pub disabled: bool,
    /// Author-provided test ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_id: Option<String>,
    /// Supported actions, such as `activate`.
    pub actions: Vec<String>,
    /// Whether the label and value were hidden because the node is sensitive.
    pub redacted: bool,
}

/// One node in an inspector page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeInfo {
    /// Generation-checked ID, such as `n3v0`.
    pub id: String,
    /// Parent ID; `None` for the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Child IDs in order.
    pub children: Vec<String>,
    /// The node kind given at mount, such as `Row`.
    pub kind: String,
    /// The node's key, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<KeyInfo>,
    /// Bounds in root coordinates, with [`InspectCapability::Geometry`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<RectInfo>,
    /// Phases waiting for the next frame: the node's dirty flags.
    pub pending: Vec<String>,
    /// Semantics, with [`InspectCapability::Semantics`], if the node has any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantics: Option<SemanticsInfo>,
}

/// Phase work done by the last frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameCounters {
    /// Content functions run.
    pub composed: usize,
    /// Nodes measured.
    pub laid_out: usize,
    /// Paint functions run.
    pub painted: usize,
    /// Semantics functions run.
    pub semantics_updated: usize,
    /// Nodes created.
    pub mounted: usize,
    /// Nodes removed.
    pub unmounted: usize,
    /// Whether the scene changed.
    pub scene_changed: bool,
    /// Whether the semantic tree changed.
    pub semantics_changed: bool,
}

/// One page of an inspector snapshot (PRD §18.4). Every page of a snapshot comes from the
/// same frame: `epoch` is the frame number and `revision` the transaction version, and a
/// cursor from an older frame is refused rather than mixing two frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InspectorPage {
    /// The inspection session.
    pub session_id: String,
    /// The frame the snapshot describes.
    pub epoch: u64,
    /// The reactive transaction version after that frame.
    pub revision: u64,
    /// What this session may see.
    pub capabilities: Vec<InspectCapability>,
    /// The root node's ID.
    pub root: String,
    /// Nodes in the whole snapshot.
    pub total_nodes: usize,
    /// This page's nodes, in depth-first order.
    pub nodes: Vec<NodeInfo>,
    /// Phase counters, with [`InspectCapability::Counters`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counters: Option<FrameCounters>,
    /// Whether more pages follow; the envelope's `next_cursor` fetches the next one.
    pub partial: bool,
}

fn invalid(code: &'static str, message: String) -> ContractError {
    debug_assert!(SNAPSHOT_CODES.contains(&code));
    ContractError::InvalidSnapshot { code, message }
}

impl InspectorPage {
    /// Checks that the page leaks nothing its capabilities don't allow and that its node
    /// IDs are unique. Producers run this before replying and readers on receipt.
    pub fn validate(&self) -> Result<(), ContractError> {
        let values = self.capabilities.contains(&InspectCapability::Values);
        let mut ids = HashSet::new();
        for n in &self.nodes {
            if !ids.insert(n.id.as_str()) {
                return Err(invalid(
                    "snapshot.duplicate-node",
                    format!("node {} appears twice", n.id),
                ));
            }
            if !values && n.key.as_ref().is_some_and(|k| k.value.is_some()) {
                return Err(invalid(
                    "snapshot.value-without-capability",
                    format!("node {} shows its key without the values capability", n.id),
                ));
            }
            if let Some(s) = &n.semantics {
                if !values && s.value.is_some() {
                    return Err(invalid(
                        "snapshot.value-without-capability",
                        format!(
                            "node {} shows its value without the values capability",
                            n.id
                        ),
                    ));
                }
                let hidden = |v: &Option<String>| v.as_deref().is_none_or(|v| v == REDACTED);
                if s.redacted && !(hidden(&s.label) && hidden(&s.value)) {
                    return Err(invalid(
                        "snapshot.unredacted-sensitive",
                        format!("sensitive node {} shows its label or value", n.id),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Parses an inspector reply: the envelope first, then the page rules, and that
/// `partial` agrees with the presence of `next_cursor`.
pub fn parse_inspector_page(json: &str) -> Result<Envelope<InspectorPage>, ContractError> {
    let envelope: Envelope<InspectorPage> = parse_envelope(json)?;
    envelope.data.validate()?;
    if envelope.data.partial != envelope.next_cursor.is_some() {
        return Err(invalid(
            "snapshot.cursor-mismatch",
            "`partial` must be true exactly when `next_cursor` is set".into(),
        ));
    }
    Ok(envelope)
}

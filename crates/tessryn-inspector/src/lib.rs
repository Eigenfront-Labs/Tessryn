//! Read-only inspection of a running UI (PRD §18.4, ADR-015, gate M7).
//!
//! This crate belongs to the development plane: release apps never link it, which
//! `tools/check-layers.mjs` enforces. An [`Inspector`] turns a [`Composer`]'s last
//! finished frame into paged [`InspectorPage`] snapshots and answers semantic selector
//! queries. It can only read: there is no call that writes state, runs code or changes
//! the tree.
//!
//! What a session sees is limited by its capabilities. Field values and text keys need
//! [`InspectCapability::Values`], which is off unless asked for, and nodes marked
//! [`sensitive`](tessryn_core::semantics::Semantics::sensitive) always show `[redacted]`
//! instead of their label and value, even to label selectors.
//!
//! Every page of a snapshot describes the same frame. A cursor from an earlier frame is
//! refused with `inspect.stale-cursor`, and a node ID whose node was removed with
//! `inspect.stale-node`, so a tool never mixes two frames or reads a reused slot.
//!
//! Not built yet: a local transport with authentication, which arrives with the CLI.

#![warn(missing_docs)]

use std::collections::BTreeMap;
use std::fmt;

use tessryn_contracts::{
    Diagnostic, DiagnosticCode, Envelope, FrameCounters, InspectCapability, InspectorPage, KeyInfo,
    NodeInfo, REDACTED, RectInfo, SemanticsInfo, Severity, Status,
};
use tessryn_core::semantics::Semantics;
use tessryn_core::{Composer, Key, NodeId};
use tessryn_types::{DiagnosticDoc, DiagnosticLevel::Error};

/// The largest page a session may ask for.
pub const MAX_PAGE_SIZE: usize = 1000;

/// Every code the inspector reports.
pub const DIAGNOSTICS: &[DiagnosticDoc] = &[
    DiagnosticDoc {
        code: "inspect.no-frame",
        level: Error,
        summary: "The UI hasn't finished a frame yet, so there is nothing to inspect.",
        fix: "Run at least one frame before taking a snapshot.",
    },
    DiagnosticDoc {
        code: "inspect.bad-page-size",
        level: Error,
        summary: "A session asked for a page size of zero or above the maximum of 1000 nodes.",
        fix: "Ask for between 1 and 1000 nodes per page.",
    },
    DiagnosticDoc {
        code: "inspect.bad-cursor",
        level: Error,
        summary: "A snapshot cursor isn't one the inspector issued.",
        fix: "Pass the next_cursor value from the previous page unchanged.",
    },
    DiagnosticDoc {
        code: "inspect.stale-cursor",
        level: Error,
        summary: "A snapshot cursor belongs to an earlier frame, so its pages would mix two frames.",
        fix: "Start a new snapshot without a cursor.",
    },
    DiagnosticDoc {
        code: "inspect.bad-node-id",
        level: Error,
        summary: "A node ID isn't in the form n<index>v<generation>, such as n3v0.",
        fix: "Use a node ID copied from a snapshot.",
    },
    DiagnosticDoc {
        code: "inspect.stale-node",
        level: Error,
        summary: "The node was removed; its ID will never find another node.",
        fix: "Take a new snapshot or find the node again with a semantic selector.",
    },
    DiagnosticDoc {
        code: "inspect.missing-capability",
        level: Error,
        summary: "The query needs a capability this session wasn't granted.",
        fix: "Start a session with the capability, or query something it allows.",
    },
    DiagnosticDoc {
        code: "inspect.no-match",
        level: Error,
        summary: "No node matches the selector.",
        fix: "Check the test ID, role and label against a snapshot.",
    },
    DiagnosticDoc {
        code: "inspect.ambiguous-selector",
        level: Error,
        summary: "More than one node matches the selector, so the target is unclear.",
        fix: "Give the node a unique test ID and select by it.",
    },
];

/// Why an inspection request was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectError {
    /// One of the codes in [`DIAGNOSTICS`], or a `snapshot.*` code if a page failed its
    /// own leak check.
    pub code: &'static str,
    /// What happened, in plain words.
    pub message: String,
}

impl InspectError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        debug_assert!(
            DIAGNOSTICS.iter().any(|d| d.code == code),
            "undocumented code {code}"
        );
        Self {
            code,
            message: message.into(),
        }
    }

    /// The error as a contract diagnostic.
    pub fn to_diagnostic(&self) -> Diagnostic {
        Diagnostic::new(
            DiagnosticCode::new(self.code).expect("inspector codes are valid"),
            Severity::Error,
            self.message.clone(),
        )
    }
}

impl fmt::Display for InspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for InspectError {}

/// How to find a node without using screen coordinates (PRD §18.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selector {
    /// The node with this author-provided test ID.
    TestId(String),
    /// The node with this role and, if given, exactly this label. Sensitive nodes'
    /// labels never match, so a selector can't be used to guess them.
    Role {
        /// Role name, such as `checkbox`.
        role: String,
        /// Exact label.
        label: Option<String>,
    },
    /// A node ID from an earlier snapshot.
    Node(String),
}

/// A read-only inspection session.
#[derive(Debug, Clone)]
pub struct Inspector {
    session_id: String,
    capabilities: Vec<InspectCapability>,
    page_size: usize,
}

/// The capabilities a session gets unless it asks for more: everything except values.
pub const DEFAULT_CAPABILITIES: &[InspectCapability] = &[
    InspectCapability::Tree,
    InspectCapability::Geometry,
    InspectCapability::Semantics,
    InspectCapability::Counters,
];

impl Inspector {
    /// Starts a session. `Tree` is always granted, since every snapshot lists nodes.
    pub fn new(
        session_id: impl Into<String>,
        capabilities: &[InspectCapability],
        page_size: usize,
    ) -> Result<Self, InspectError> {
        if !(1..=MAX_PAGE_SIZE).contains(&page_size) {
            return Err(InspectError::new(
                "inspect.bad-page-size",
                format!("page size {page_size} is outside 1..={MAX_PAGE_SIZE}"),
            ));
        }
        let mut caps = vec![InspectCapability::Tree];
        for c in capabilities {
            if !caps.contains(c) {
                caps.push(*c);
            }
        }
        Ok(Self {
            session_id: session_id.into(),
            capabilities: caps,
            page_size,
        })
    }

    /// The session's capabilities.
    pub fn capabilities(&self) -> &[InspectCapability] {
        &self.capabilities
    }

    fn can(&self, c: InspectCapability) -> bool {
        self.capabilities.contains(&c)
    }

    fn need(&self, c: InspectCapability, what: &str) -> Result<(), InspectError> {
        if self.can(c) {
            Ok(())
        } else {
            Err(InspectError::new(
                "inspect.missing-capability",
                format!("{what} needs the {c:?} capability"),
            ))
        }
    }

    fn epoch(ui: &Composer) -> Result<u64, InspectError> {
        match ui.last_report().frame {
            0 => Err(InspectError::new(
                "inspect.no-frame",
                "no frame has finished yet",
            )),
            e => Ok(e),
        }
    }

    /// The mounted nodes in depth-first order, with their parents.
    fn walk(ui: &Composer) -> Vec<(NodeId, Option<NodeId>)> {
        let mut out = Vec::new();
        let mut stack = vec![(ui.root(), None)];
        while let Some((node, parent)) = stack.pop() {
            out.push((node, parent));
            stack.extend(ui.children(node).iter().rev().map(|c| (*c, Some(node))));
        }
        out
    }

    fn semantics_info(&self, s: &Semantics) -> SemanticsInfo {
        let values = self.can(InspectCapability::Values);
        let hide = |v: &Option<String>| {
            if s.sensitive {
                v.as_ref().map(|_| REDACTED.to_owned())
            } else {
                v.clone()
            }
        };
        SemanticsInfo {
            role: s.role.as_str().to_owned(),
            label: hide(&s.label),
            value: if values { hide(&s.value) } else { None },
            checked: s.checked,
            disabled: s.disabled,
            test_id: s.test_id.clone(),
            actions: s.actions.iter().map(|a| a.as_str().to_owned()).collect(),
            redacted: s.sensitive,
        }
    }

    fn node_info(&self, ui: &Composer, node: NodeId, parent: Option<NodeId>) -> NodeInfo {
        let values = self.can(InspectCapability::Values);
        NodeInfo {
            id: node.to_string(),
            parent: parent.map(|p| p.to_string()),
            children: ui.children(node).iter().map(ToString::to_string).collect(),
            kind: ui.kind(node).unwrap_or_default().to_owned(),
            key: ui.key(node).map(|k| match k {
                Key::Int(i) => KeyInfo {
                    kind: "int".into(),
                    value: values.then(|| i.to_string()),
                },
                Key::Str(s) => KeyInfo {
                    kind: "text".into(),
                    value: values.then(|| s.to_string()),
                },
            }),
            bounds: self
                .can(InspectCapability::Geometry)
                .then(|| ui.bounds(node))
                .flatten()
                .map(|r| RectInfo {
                    x: r.origin.x,
                    y: r.origin.y,
                    width: r.size.width,
                    height: r.size.height,
                }),
            pending: ui
                .pending_phases(node)
                .iter()
                .map(|p| p.as_str().to_owned())
                .collect(),
            semantics: self
                .can(InspectCapability::Semantics)
                .then(|| ui.semantics(node))
                .flatten()
                .map(|s| self.semantics_info(&s)),
        }
    }

    /// One page of a snapshot of the last finished frame. Without a cursor it starts a
    /// new snapshot; with one it continues the snapshot that issued it. The second value
    /// is the cursor for the next page, if there is one.
    pub fn snapshot(
        &self,
        ui: &Composer,
        cursor: Option<&str>,
    ) -> Result<(InspectorPage, Option<String>), InspectError> {
        let epoch = Self::epoch(ui)?;
        let offset = match cursor {
            None => 0,
            Some(c) => {
                let (e, o) = c
                    .strip_prefix('e')
                    .and_then(|r| r.split_once(".o"))
                    .and_then(|(e, o)| Some((e.parse::<u64>().ok()?, o.parse::<usize>().ok()?)))
                    .ok_or_else(|| {
                        InspectError::new(
                            "inspect.bad-cursor",
                            format!("{c:?} is not a snapshot cursor"),
                        )
                    })?;
                if e != epoch {
                    return Err(InspectError::new(
                        "inspect.stale-cursor",
                        format!("the cursor is for frame {e}, but the UI is now at frame {epoch}"),
                    ));
                }
                o
            }
        };
        let all = Self::walk(ui);
        // Cursors are only ever issued for a later page that has nodes, so one at the
        // start or at (or past) the end was made up.
        let issued = cursor.is_none() || (offset > 0 && offset < all.len());
        if !issued {
            return Err(InspectError::new(
                "inspect.bad-cursor",
                "the cursor points outside the snapshot",
            ));
        }
        let end = (offset + self.page_size).min(all.len());
        let nodes = all[offset..end]
            .iter()
            .map(|(n, p)| self.node_info(ui, *n, *p))
            .collect();
        let next = (end < all.len()).then(|| format!("e{epoch}.o{end}"));
        let r = ui.last_report();
        let page = InspectorPage {
            session_id: self.session_id.clone(),
            epoch,
            revision: r.version,
            capabilities: self.capabilities.clone(),
            root: ui.root().to_string(),
            total_nodes: all.len(),
            nodes,
            counters: self
                .can(InspectCapability::Counters)
                .then_some(FrameCounters {
                    composed: r.composed,
                    laid_out: r.laid_out,
                    painted: r.painted,
                    semantics_updated: r.semantics_updated,
                    mounted: r.mounted,
                    unmounted: r.unmounted,
                    scene_changed: r.scene_changed,
                    semantics_changed: r.semantics_changed,
                }),
            partial: next.is_some(),
        };
        // A second line of defence: a page that would leak is refused, never sent.
        page.validate().map_err(|e| InspectError {
            code: e.code(),
            message: e.to_string(),
        })?;
        Ok((page, next))
    }

    /// Every node of the last frame, reading all pages. Fails if a frame runs between pages.
    pub fn snapshot_all(&self, ui: &Composer) -> Result<Vec<NodeInfo>, InspectError> {
        let (mut page, mut next) = self.snapshot(ui, None)?;
        let mut nodes = std::mem::take(&mut page.nodes);
        while let Some(c) = next {
            let (mut page, n) = self.snapshot(ui, Some(&c))?;
            nodes.append(&mut page.nodes);
            next = n;
        }
        Ok(nodes)
    }

    /// The single node a selector names, as of the last frame.
    pub fn find(&self, ui: &Composer, selector: &Selector) -> Result<NodeInfo, InspectError> {
        Self::epoch(ui)?;
        let all = Self::walk(ui);
        let matches: Vec<&(NodeId, Option<NodeId>)> = match selector {
            Selector::Node(id) => {
                let node: NodeId = id.parse().map_err(|()| {
                    InspectError::new("inspect.bad-node-id", format!("{id:?} is not a node ID"))
                })?;
                if !ui.is_mounted(node) {
                    return Err(InspectError::new(
                        "inspect.stale-node",
                        format!("node {id} was removed"),
                    ));
                }
                all.iter().filter(|(n, _)| *n == node).collect()
            }
            Selector::TestId(want) => {
                self.need(InspectCapability::Semantics, "a test ID selector")?;
                all.iter()
                    .filter(|(n, _)| {
                        ui.semantics(*n)
                            .is_some_and(|s| s.test_id.as_deref() == Some(want))
                    })
                    .collect()
            }
            Selector::Role { role, label } => {
                self.need(InspectCapability::Semantics, "a role selector")?;
                all.iter()
                    .filter(|(n, _)| {
                        ui.semantics(*n).is_some_and(|s| {
                            s.role.as_str() == role
                                && label
                                    .as_ref()
                                    .is_none_or(|l| !s.sensitive && s.label.as_deref() == Some(l))
                        })
                    })
                    .collect()
            }
        };
        match matches.as_slice() {
            [] => Err(InspectError::new(
                "inspect.no-match",
                format!("nothing matches {selector:?}"),
            )),
            [(n, p)] => Ok(self.node_info(ui, *n, *p)),
            many => Err(InspectError::new(
                "inspect.ambiguous-selector",
                format!(
                    "{} nodes match {selector:?}: {}",
                    many.len(),
                    many.iter()
                        .map(|(n, _)| n.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )),
        }
    }

    /// A snapshot page as a versioned JSON reply, or an error reply explaining the refusal.
    pub fn snapshot_reply(
        &self,
        ui: &Composer,
        cursor: Option<&str>,
        revision: &str,
        target: &str,
    ) -> Envelope<serde_json::Value> {
        let mut e = Envelope::ok(&self.session_id, revision, target, serde_json::Value::Null);
        e.capabilities = vec!["inspect".into()];
        match self.snapshot(ui, cursor) {
            Ok((page, next)) => {
                e.data = serde_json::to_value(page).expect("pages serialize");
                e.next_cursor = next;
            }
            Err(err) => {
                e.status = Status::Error;
                e.diagnostics.push(err.to_diagnostic());
            }
        }
        e
    }
}

/// What changed between two full snapshots, by node ID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotDiff {
    /// Nodes only in the later snapshot.
    pub added: Vec<String>,
    /// Nodes only in the earlier snapshot.
    pub removed: Vec<String>,
    /// Nodes in both whose structure, bounds, semantics or dirty flags differ.
    pub changed: Vec<String>,
}

impl SnapshotDiff {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Compares two full snapshots, such as two results of [`Inspector::snapshot_all`].
pub fn diff(before: &[NodeInfo], after: &[NodeInfo]) -> SnapshotDiff {
    let old: BTreeMap<&str, &NodeInfo> = before.iter().map(|n| (n.id.as_str(), n)).collect();
    let new: BTreeMap<&str, &NodeInfo> = after.iter().map(|n| (n.id.as_str(), n)).collect();
    SnapshotDiff {
        added: new
            .keys()
            .filter(|k| !old.contains_key(*k))
            .map(|k| (*k).to_owned())
            .collect(),
        removed: old
            .keys()
            .filter(|k| !new.contains_key(*k))
            .map(|k| (*k).to_owned())
            .collect(),
        changed: new
            .iter()
            .filter(|(k, n)| old.get(*k).is_some_and(|o| o != *n))
            .map(|(k, _)| (*k).to_owned())
            .collect(),
    }
}

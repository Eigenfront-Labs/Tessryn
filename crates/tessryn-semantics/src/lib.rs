//! Semantic nodes for accessibility and testing (PRD §7, §18.4; ADR-007).
//!
//! A node describes itself with [`Semantics`]: a [`Role`], a label, a value, state and
//! the [`Action`]s it supports. The composer combines these with layout bounds into a
//! [`SemanticTree`], which screen-reader adapters (B09) and the inspector and test
//! runner (B12, B13) read. Tests select nodes by role, label or test ID, never by screen
//! coordinates.
//!
//! [`SemanticTree::validate`] reports common accessibility mistakes, such as a button
//! without a label or a touch target smaller than [`MIN_TOUCH_TARGET`].

#![warn(missing_docs)]

use std::fmt;

use tessryn_types::{NodeId, Rect};

/// The smallest comfortable touch target, in logical units (Apple's 44 pt guideline;
/// Material recommends 48 dp).
pub const MIN_TOUCH_TARGET: f32 = 44.0;

/// Every diagnostic code [`SemanticTree::validate`] reports.
pub const DIAGNOSTICS: &[tessryn_types::DiagnosticDoc] = &[
    tessryn_types::DiagnosticDoc {
        code: "semantics.missing-label",
        level: tessryn_types::DiagnosticLevel::Error,
        summary: "A button, checkbox or text field has no label, so screen readers can't announce it.",
        fix: "Give the control a label that says what it does.",
    },
    tessryn_types::DiagnosticDoc {
        code: "semantics.small-touch-target",
        level: tessryn_types::DiagnosticLevel::Warning,
        summary: "An enabled control is smaller than 44x44 logical units, which is hard to tap.",
        fix: "Increase the control's size or padding to at least 44x44.",
    },
    tessryn_types::DiagnosticDoc {
        code: "semantics.duplicate-test-id",
        level: tessryn_types::DiagnosticLevel::Error,
        summary: "Two nodes share a test ID, so tests can't tell them apart.",
        fix: "Make each test ID unique on the screen.",
    },
];

/// What a node is, for assistive technology.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Role {
    /// A container with no meaning of its own.
    #[default]
    Group,
    /// Static text.
    Text,
    /// A heading.
    Header,
    /// A button.
    Button,
    /// A checkbox.
    Checkbox,
    /// An editable text field.
    TextField,
    /// A list.
    List,
    /// An item in a list.
    ListItem,
    /// An image.
    Image,
}

impl Role {
    /// The role's lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Group => "group",
            Role::Text => "text",
            Role::Header => "header",
            Role::Button => "button",
            Role::Checkbox => "checkbox",
            Role::TextField => "text-field",
            Role::List => "list",
            Role::ListItem => "list-item",
            Role::Image => "image",
        }
    }

    /// Whether users interact with it, so it needs a label and a usable size.
    pub fn is_control(self) -> bool {
        matches!(self, Role::Button | Role::Checkbox | Role::TextField)
    }
}

/// Something assistive technology or a test can ask a node to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Tap or press.
    Activate,
    /// Flip a checkbox or switch.
    Toggle,
    /// Replace the text of a field.
    SetText,
    /// Move keyboard or screen-reader focus here.
    Focus,
    /// Scroll forward by a page.
    ScrollForward,
    /// Scroll back by a page.
    ScrollBackward,
}

impl Action {
    /// The action's stable name, such as `set-text`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::Toggle => "toggle",
            Self::SetText => "set-text",
            Self::Focus => "focus",
            Self::ScrollForward => "scroll-forward",
            Self::ScrollBackward => "scroll-backward",
        }
    }
}

/// A node's semantic description.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Semantics {
    /// What it is.
    pub role: Role,
    /// What a screen reader announces.
    pub label: Option<String>,
    /// Its current value, such as a field's text.
    pub value: Option<String>,
    /// Checked state, for checkboxes.
    pub checked: Option<bool>,
    /// Whether it is disabled.
    pub disabled: bool,
    /// A stable ID for tests, set by the app author where role and label are ambiguous.
    pub test_id: Option<String>,
    /// Whether the label and value hold private data, such as a password or a payment
    /// field. Development tools never show a sensitive node's label or value.
    pub sensitive: bool,
    /// What it supports.
    pub actions: Vec<Action>,
}

impl Semantics {
    /// A node with a role and nothing else.
    pub fn new(role: Role) -> Self {
        Self {
            role,
            ..Self::default()
        }
    }

    /// Static text.
    pub fn text(label: impl Into<String>) -> Self {
        Self::new(Role::Text).label(label)
    }

    /// A button.
    pub fn button(label: impl Into<String>) -> Self {
        Self::new(Role::Button)
            .label(label)
            .action(Action::Activate)
            .action(Action::Focus)
    }

    /// A checkbox.
    pub fn checkbox(label: impl Into<String>, checked: bool) -> Self {
        Self {
            checked: Some(checked),
            ..Self::new(Role::Checkbox)
                .label(label)
                .action(Action::Toggle)
                .action(Action::Focus)
        }
    }

    /// An editable text field.
    pub fn text_field(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            value: Some(value.into()),
            ..Self::new(Role::TextField)
                .label(label)
                .action(Action::SetText)
                .action(Action::Focus)
        }
    }

    /// Sets the label.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Adds a supported action.
    pub fn action(mut self, action: Action) -> Self {
        if !self.actions.contains(&action) {
            self.actions.push(action);
        }
        self
    }

    /// Sets the test ID.
    pub fn test_id(mut self, id: impl Into<String>) -> Self {
        self.test_id = Some(id.into());
        self
    }

    /// Marks its label and value as private, so development tools never show them.
    pub fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }

    /// Marks it disabled. Disabled nodes keep their actions listed but must not run them.
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}

/// One node in a [`SemanticTree`].
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticNode {
    /// The UI node it describes.
    pub id: NodeId,
    /// Its description.
    pub semantics: Semantics,
    /// Its bounds in root coordinates.
    pub bounds: Rect,
    /// Index of the nearest semantic ancestor, if any.
    pub parent: Option<usize>,
    /// Indexes of semantic children, in order.
    pub children: Vec<usize>,
}

/// A snapshot of the semantic nodes, in document order (depth first). Nodes without
/// semantics are left out; their semantic descendants attach to the nearest semantic
/// ancestor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SemanticTree {
    nodes: Vec<SemanticNode>,
}

/// A problem found by [`SemanticTree::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticIssue {
    /// Stable code, such as `semantics.missing-label`.
    pub code: &'static str,
    /// The node involved.
    pub node: NodeId,
    /// Human-readable explanation.
    pub message: String,
}

impl fmt::Display for SemanticIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}): {}", self.code, self.node, self.message)
    }
}

impl SemanticTree {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a node under the node at `parent` (an index returned earlier) and
    /// returns its index. Append in depth-first order.
    pub fn push(
        &mut self,
        id: NodeId,
        semantics: Semantics,
        bounds: Rect,
        parent: Option<usize>,
    ) -> usize {
        let index = self.nodes.len();
        self.nodes.push(SemanticNode {
            id,
            semantics,
            bounds,
            parent,
            children: Vec::new(),
        });
        if let Some(p) = parent.and_then(|p| self.nodes.get_mut(p)) {
            p.children.push(index);
        }
        index
    }

    /// Every node, in document order.
    pub fn nodes(&self) -> &[SemanticNode] {
        &self.nodes
    }

    /// The node for a UI node, if it has semantics.
    pub fn get(&self, id: NodeId) -> Option<&SemanticNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The node with this test ID.
    pub fn by_test_id(&self, test_id: &str) -> Option<&SemanticNode> {
        self.nodes
            .iter()
            .find(|n| n.semantics.test_id.as_deref() == Some(test_id))
    }

    /// Nodes with this role and exact label, in document order.
    pub fn by_role_and_label(&self, role: Role, label: &str) -> Vec<&SemanticNode> {
        self.nodes
            .iter()
            .filter(|n| n.semantics.role == role && n.semantics.label.as_deref() == Some(label))
            .collect()
    }

    /// Nodes with this role, in document order.
    pub fn by_role(&self, role: Role) -> Vec<&SemanticNode> {
        self.nodes
            .iter()
            .filter(|n| n.semantics.role == role)
            .collect()
    }

    /// Reports controls without labels, controls smaller than [`MIN_TOUCH_TARGET`], and
    /// repeated test IDs.
    pub fn validate(&self) -> Vec<SemanticIssue> {
        let mut issues = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            let s = &n.semantics;
            if s.role.is_control() && s.label.as_deref().is_none_or(|l| l.trim().is_empty()) {
                issues.push(SemanticIssue {
                    code: "semantics.missing-label",
                    node: n.id,
                    message: format!("{} has no label for screen readers", s.role.as_str()),
                });
            }
            let size = n.bounds.size;
            if s.role.is_control()
                && !s.disabled
                && (size.width < MIN_TOUCH_TARGET || size.height < MIN_TOUCH_TARGET)
            {
                issues.push(SemanticIssue {
                    code: "semantics.small-touch-target",
                    node: n.id,
                    message: format!(
                        "{} is {}x{}; touch targets should be at least {MIN_TOUCH_TARGET}x{MIN_TOUCH_TARGET}",
                        s.role.as_str(),
                        size.width,
                        size.height
                    ),
                });
            }
            if let Some(id) = &s.test_id
                && self.nodes[..i]
                    .iter()
                    .any(|o| o.semantics.test_id.as_ref() == Some(id))
            {
                issues.push(SemanticIssue {
                    code: "semantics.duplicate-test-id",
                    node: n.id,
                    message: format!("test ID {id:?} is used more than once"),
                });
            }
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessryn_types::{Arena, NodeId};

    fn ids(n: usize) -> Vec<NodeId> {
        let mut arena: Arena<(), NodeId> = Arena::new();
        (0..n).map(|_| arena.insert(())).collect()
    }

    #[test]
    fn tree_queries_and_validation() {
        let id = ids(4);
        let mut tree = SemanticTree::new();
        let list = tree.push(
            id[0],
            Semantics::new(Role::List),
            Rect::new(0.0, 0.0, 300.0, 200.0),
            None,
        );
        tree.push(
            id[1],
            Semantics::checkbox("Buy milk", false).test_id("row"),
            Rect::new(0.0, 0.0, 48.0, 48.0),
            Some(list),
        );
        tree.push(
            id[2],
            Semantics::button(""),
            Rect::new(0.0, 48.0, 20.0, 20.0),
            Some(list),
        );
        tree.push(
            id[3],
            Semantics::text("note").test_id("row"),
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Some(list),
        );

        assert_eq!(tree.nodes()[list].children, [1, 2, 3]);
        assert_eq!(tree.by_test_id("row").map(|n| n.id), Some(id[1]));
        assert_eq!(tree.by_role_and_label(Role::Checkbox, "Buy milk").len(), 1);
        assert!(
            tree.get(id[1])
                .unwrap()
                .semantics
                .actions
                .contains(&Action::Toggle)
        );

        let codes: Vec<_> = tree
            .validate()
            .into_iter()
            .map(|i| (i.code, i.node))
            .collect();
        assert_eq!(
            codes,
            [
                ("semantics.missing-label", id[2]),
                ("semantics.small-touch-target", id[2]),
                ("semantics.duplicate-test-id", id[3]),
            ]
        );
    }
}

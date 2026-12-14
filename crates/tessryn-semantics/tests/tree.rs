//! The semantic tree on its own: roles, actions, builders, queries and every
//! validation rule, including the boundaries where a rule starts or stops firing.

use std::collections::HashSet;

use tessryn_semantics::{Action, DIAGNOSTICS, MIN_TOUCH_TARGET, Role, SemanticTree, Semantics};
use tessryn_types::{Arena, NodeId, Rect};

const ROLES: [Role; 9] = [
    Role::Group,
    Role::Text,
    Role::Header,
    Role::Button,
    Role::Checkbox,
    Role::TextField,
    Role::List,
    Role::ListItem,
    Role::Image,
];

const ACTIONS: [Action; 6] = [
    Action::Activate,
    Action::Toggle,
    Action::SetText,
    Action::Focus,
    Action::ScrollForward,
    Action::ScrollBackward,
];

fn ids(n: usize) -> Vec<NodeId> {
    let mut arena: Arena<(), NodeId> = Arena::new();
    (0..n).map(|_| arena.insert(())).collect()
}

fn big() -> Rect {
    Rect::new(0.0, 0.0, 48.0, 48.0)
}

/// A one-node tree, validated, as `(code, node)` pairs.
fn issues(semantics: Semantics, bounds: Rect) -> Vec<&'static str> {
    let mut tree = SemanticTree::new();
    tree.push(ids(1)[0], semantics, bounds, None);
    tree.validate().into_iter().map(|i| i.code).collect()
}

#[test]
fn role_and_action_names_are_unique_and_kebab_case() {
    let names: HashSet<_> = ROLES.iter().map(|r| r.as_str()).collect();
    assert_eq!(names.len(), ROLES.len(), "two roles share a name");
    let actions: HashSet<_> = ACTIONS.iter().map(|a| a.as_str()).collect();
    assert_eq!(actions.len(), ACTIONS.len(), "two actions share a name");
    for name in names.iter().chain(&actions) {
        assert!(
            name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{name:?} isn't kebab-case"
        );
    }
    assert_eq!(Role::default(), Role::Group);
}

#[test]
fn only_buttons_checkboxes_and_text_fields_are_controls() {
    let controls: Vec<_> = ROLES.iter().filter(|r| r.is_control()).collect();
    assert_eq!(controls, [&Role::Button, &Role::Checkbox, &Role::TextField]);
}

#[test]
fn builders_set_the_role_state_and_actions_a_screen_reader_needs() {
    let b = Semantics::button("Add");
    assert_eq!((b.role, b.label.as_deref()), (Role::Button, Some("Add")));
    assert_eq!(b.actions, [Action::Activate, Action::Focus]);

    let c = Semantics::checkbox("Done", true);
    assert_eq!((c.role, c.checked), (Role::Checkbox, Some(true)));
    assert_eq!(c.actions, [Action::Toggle, Action::Focus]);

    let f = Semantics::text_field("Title", "milk");
    assert_eq!(
        (f.role, f.value.as_deref()),
        (Role::TextField, Some("milk"))
    );
    assert_eq!(f.actions, [Action::SetText, Action::Focus]);

    let t = Semantics::text("Hello");
    assert_eq!((t.role, t.label.as_deref()), (Role::Text, Some("Hello")));
    assert!(t.actions.is_empty() && t.checked.is_none() && t.value.is_none());

    let s = Semantics::new(Role::Image)
        .test_id("logo")
        .sensitive()
        .disabled();
    assert_eq!(s.test_id.as_deref(), Some("logo"));
    assert!(s.sensitive && s.disabled);
    let plain = Semantics::new(Role::Image);
    assert!(!plain.sensitive && !plain.disabled && plain.test_id.is_none());
}

#[test]
fn adding_an_action_twice_keeps_one_copy_in_first_order() {
    let s = Semantics::button("Go")
        .action(Action::Focus)
        .action(Action::ScrollForward)
        .action(Action::Activate);
    assert_eq!(
        s.actions,
        [Action::Activate, Action::Focus, Action::ScrollForward]
    );
}

#[test]
fn push_links_parents_and_children_in_order() {
    let id = ids(5);
    let mut tree = SemanticTree::new();
    let root = tree.push(id[0], Semantics::new(Role::List), big(), None);
    let a = tree.push(id[1], Semantics::new(Role::ListItem), big(), Some(root));
    let b = tree.push(id[2], Semantics::new(Role::ListItem), big(), Some(root));
    let inner = tree.push(id[3], Semantics::text("x"), big(), Some(a));
    assert_eq!(
        (root, a, b, inner),
        (0, 1, 2, 3),
        "indexes are insertion order"
    );
    assert_eq!(tree.nodes()[root].children, [a, b]);
    assert_eq!(tree.nodes()[a].children, [inner]);
    assert_eq!(tree.nodes()[inner].parent, Some(a));
    assert_eq!(tree.nodes()[root].parent, None);

    // A parent index that doesn't exist yet is kept on the node but links nothing.
    let orphan = tree.push(id[4], Semantics::text("y"), big(), Some(99));
    assert_eq!(tree.nodes()[orphan].parent, Some(99));
    assert!(tree.nodes().iter().all(|n| !n.children.contains(&orphan)));
}

#[test]
fn queries_find_by_id_test_id_role_and_label() {
    let id = ids(5);
    let mut tree = SemanticTree::new();
    tree.push(id[0], Semantics::button("Add").test_id("add"), big(), None);
    tree.push(id[1], Semantics::checkbox("Milk", false), big(), None);
    tree.push(id[2], Semantics::checkbox("Eggs", true), big(), None);
    tree.push(id[3], Semantics::checkbox("Milk", true), big(), None);

    assert_eq!(tree.get(id[2]).map(|n| n.id), Some(id[2]));
    assert!(tree.get(id[4]).is_none(), "an ID not in the tree");
    assert_eq!(tree.by_test_id("add").map(|n| n.id), Some(id[0]));
    assert!(tree.by_test_id("missing").is_none());

    let milk: Vec<_> = tree
        .by_role_and_label(Role::Checkbox, "Milk")
        .iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(milk, [id[1], id[3]], "every match, in tree order");
    assert!(
        tree.by_role_and_label(Role::Button, "Milk").is_empty(),
        "role must match too"
    );

    let boxes: Vec<_> = tree.by_role(Role::Checkbox).iter().map(|n| n.id).collect();
    assert_eq!(boxes, [id[1], id[2], id[3]]);
    assert!(tree.by_role(Role::Image).is_empty());
    assert!(SemanticTree::new().nodes().is_empty());
}

#[test]
fn a_control_needs_a_label_that_is_not_blank() {
    for label in ["", "   ", "\t\n"] {
        assert_eq!(
            issues(Semantics::button(label), big()),
            ["semantics.missing-label"],
            "{label:?}"
        );
    }
    assert_eq!(
        issues(Semantics::new(Role::Checkbox), big()),
        ["semantics.missing-label"]
    );
    assert!(issues(Semantics::button("Save"), big()).is_empty());
    assert!(
        issues(Semantics::new(Role::Image), big()).is_empty(),
        "not a control"
    );
    assert!(issues(Semantics::new(Role::Group), Rect::default()).is_empty());
}

#[test]
fn touch_targets_must_be_44_by_44_unless_disabled() {
    let m = MIN_TOUCH_TARGET;
    assert_eq!(m, 44.0);
    let at = |w: f32, h: f32| issues(Semantics::button("Go"), Rect::new(0.0, 0.0, w, h));
    assert!(at(m, m).is_empty(), "exactly 44x44 is fine");
    assert_eq!(at(m - 0.5, m), ["semantics.small-touch-target"], "narrow");
    assert_eq!(at(m, m - 0.5), ["semantics.small-touch-target"], "short");
    assert!(
        issues(
            Semantics::button("Go").disabled(),
            Rect::new(0.0, 0.0, 1.0, 1.0)
        )
        .is_empty(),
        "a disabled control can't be tapped"
    );
    assert!(
        issues(Semantics::text("tiny"), Rect::new(0.0, 0.0, 1.0, 1.0)).is_empty(),
        "text isn't a touch target"
    );
}

#[test]
fn every_repeat_of_a_test_id_is_reported_but_not_the_first() {
    let id = ids(4);
    let mut tree = SemanticTree::new();
    for (i, node) in id.iter().enumerate() {
        let test_id = if i == 2 { "other" } else { "row" };
        tree.push(*node, Semantics::text("x").test_id(test_id), big(), None);
    }
    let found: Vec<_> = tree
        .validate()
        .into_iter()
        .map(|i| (i.code, i.node))
        .collect();
    assert_eq!(
        found,
        [
            ("semantics.duplicate-test-id", id[1]),
            ("semantics.duplicate-test-id", id[3])
        ]
    );
}

#[test]
fn issues_name_their_node_and_every_code_is_documented() {
    let id = ids(1)[0];
    let mut tree = SemanticTree::new();
    tree.push(
        id,
        Semantics::new(Role::TextField),
        Rect::new(0.0, 0.0, 10.0, 10.0),
        None,
    );
    let found = tree.validate();
    assert_eq!(found.len(), 2);
    let documented: HashSet<_> = DIAGNOSTICS.iter().map(|d| d.code).collect();
    for issue in &found {
        assert!(
            documented.contains(issue.code),
            "{} isn't in DIAGNOSTICS",
            issue.code
        );
        let shown = issue.to_string();
        assert!(
            shown.starts_with(issue.code) && shown.contains(&id.to_string()),
            "{shown}"
        );
        assert!(issue.message.contains("text-field"), "{}", issue.message);
    }
    assert_eq!(
        DIAGNOSTICS.len(),
        documented.len(),
        "a code is documented twice"
    );
}

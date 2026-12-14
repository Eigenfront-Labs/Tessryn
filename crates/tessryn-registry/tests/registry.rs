//! Registry generation from compiled component declarations (PRD §18.2, gate M6).
//!
//! The fixture components below are compiled Rust. The registry is generated from them
//! and compared with `tests/golden/fixture-registry.json`, so any change to a
//! declaration shows up as a registry diff. To accept an intended change, run the tests
//! with `TESSRYN_UPDATE_GOLDEN=1` and review the diff.

use std::path::PathBuf;

use tessryn_contracts::parse_registry;
use tessryn_core::component::{Component, ComponentDescriptor, public_components};
use tessryn_core::scene::Color;
use tessryn_core::semantics::Role;
use tessryn_registry::{build_registry, registry_reply};

tessryn_core::component! {
    /// A box the user can tick, with a label.
    pub struct Checkbox {
        id: "tessryn.fixtures.Checkbox",
        role: Some(Role::Checkbox),
        stability: Experimental,
        since: "0.1.0",
        platforms: [Android, Ios, Macos],
        required: {
            /// What the checkbox controls.
            label: String,
        },
        optional: {
            /// Whether it is ticked.
            checked: bool = false,
            /// Colour of the tick.
            tint: Color = Color::rgb8(0x1f, 0x6f, 0x6b),
            /// Smallest touch target, in logical units.
            min_size: f32 = 44.0,
        },
        events: {
            /// Fired with the new state when tapped.
            on_toggle: bool,
        },
    }
}

tessryn_core::component! {
    /// A single line of editable text.
    pub struct TextField {
        id: "tessryn.fixtures.TextField",
        role: Some(Role::TextField),
        stability: Experimental,
        since: "0.1.0",
        platforms: [Android, Macos],
        required: {
            /// What the field is for, announced by screen readers.
            label: String,
            /// The current text.
            value: String,
        },
        optional: {
            /// Most characters allowed.
            max_length: u32 = 280_u32,
        },
        events: {
            /// Fired with the new text after each edit.
            on_change: String,
            /// Fired when the user submits.
            on_submit: (),
        },
    }
}

tessryn_core::component! {
    /// A gap with no role.
    pub struct Gap {
        id: "tessryn.fixtures.Gap",
        role: None,
        stability: Stable,
        since: "0.1.0",
        platforms: [Android, Ios, Macos],
        required: {},
        optional: {
            /// Size in logical units.
            size: f32 = 8.0,
        },
        events: {},
    }
}

tessryn_core::component! {
    pub struct Undocumented {
        id: "tessryn.fixtures.Undocumented",
        role: None,
        stability: Experimental,
        since: "0.1.0",
        platforms: [Android],
        required: {},
        optional: {},
        events: {},
    }
}

tessryn_core::component! {
    /// Has an event that doesn't start with on_.
    pub struct BadEvent {
        id: "tessryn.fixtures.BadEvent",
        role: None,
        stability: Experimental,
        since: "0.1.0",
        platforms: [Android],
        required: {},
        optional: {},
        events: {
            /// Fired on tap.
            tapped: (),
        },
    }
}

const FIXTURES: &[fn() -> ComponentDescriptor] =
    &[TextField::descriptor, Checkbox::descriptor, Gap::descriptor];

#[test]
fn the_registry_matches_the_compiled_fixtures() {
    // These calls only compile if the props the registry lists really exist with these
    // types: the registry and the API come from the same declaration.
    let cb = Checkbox::new("Buy milk")
        .checked(true)
        .tint(Color::WHITE)
        .min_size(48.0)
        .on_toggle(|_: bool| {});
    assert!(cb.checked && cb.on_toggle.is_some() && cb.min_size == 48.0);
    let tf = TextField::new("Title", "")
        .max_length(10_u32)
        .on_change(|_: String| {})
        .on_submit(|()| {});
    assert_eq!((tf.label.as_str(), tf.max_length), ("Title", 10));
    assert_eq!(Gap::new().size, 8.0);

    let registry = build_registry(FIXTURES, &[]).unwrap();
    let ids: Vec<_> = registry.components.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "tessryn.fixtures.Checkbox",
            "tessryn.fixtures.Gap",
            "tessryn.fixtures.TextField"
        ],
        "sorted by ID"
    );
    let tf = &registry.components[2];
    assert_eq!(
        tf.platforms,
        ["android", "macos"],
        "iOS is listed as unsupported, not unknown"
    );
    assert_eq!(tf.props.iter().filter(|p| p.required).count(), 2);

    let json = serde_json::to_string_pretty(&registry).unwrap() + "\n";
    let golden =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/fixture-registry.json");
    if std::env::var_os("TESSRYN_UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &json).unwrap();
    }
    let expected = std::fs::read_to_string(&golden)
        .expect("golden exists; run with TESSRYN_UPDATE_GOLDEN=1 to create it");
    assert_eq!(
        json, expected,
        "the registry changed; if intended, rerun with TESSRYN_UPDATE_GOLDEN=1 and review the diff"
    );
}

#[test]
fn registry_rules_apply_to_compiled_components() {
    let code = |fixtures: &[fn() -> ComponentDescriptor]| {
        build_registry(fixtures, &[]).unwrap_err().code()
    };
    assert_eq!(
        code(&[Undocumented::descriptor]),
        "registry.missing-summary"
    );
    assert_eq!(code(&[BadEvent::descriptor]), "registry.bad-event-name");
    assert_eq!(
        code(&[Gap::descriptor, Gap::descriptor]),
        "registry.duplicate-component"
    );
}

#[test]
fn the_sdk_registry_reply_is_a_valid_contract() {
    let reply = registry_reply("r1", "abc123", "aarch64-linux-android");
    let parsed = parse_registry(&reply.to_json().unwrap()).unwrap();
    assert_eq!(parsed.target, "aarch64-linux-android");
    assert_eq!(parsed.data.components.len(), public_components().len());
}

#[test]
fn the_catalogue_collects_every_crate_sorted_and_unique() {
    let all = tessryn_registry::diagnostic_catalog();
    let codes: Vec<_> = all.iter().map(|d| d.code).collect();
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(codes, sorted, "sorted, with no code twice");
    let sources: [&[tessryn_types::DiagnosticDoc]; 8] = [
        tessryn_core::DIAGNOSTICS,
        tessryn_core::layout::DIAGNOSTICS,
        tessryn_core::scene::DIAGNOSTICS,
        tessryn_core::semantics::DIAGNOSTICS,
        tessryn_contracts::DIAGNOSTICS,
        tessryn_inspector::DIAGNOSTICS,
        tessryn_reactivity::DIAGNOSTICS,
        tessryn_test::DIAGNOSTICS,
    ];
    for list in sources {
        assert!(!list.is_empty());
        for d in list {
            assert!(codes.contains(&d.code), "{} is missing", d.code);
        }
    }
    assert_eq!(all.len(), sources.iter().map(|l| l.len()).sum::<usize>());
}

#[test]
fn the_markdown_has_one_section_per_namespace_and_one_row_per_code() {
    use tessryn_types::{DiagnosticDoc, DiagnosticLevel};
    let docs = [
        DiagnosticDoc {
            code: "alpha.one",
            level: DiagnosticLevel::Error,
            summary: "First.",
            fix: "Fix one.",
        },
        DiagnosticDoc {
            code: "alpha.two",
            level: DiagnosticLevel::Warning,
            summary: "Second.",
            fix: "Fix two.",
        },
        DiagnosticDoc {
            code: "beta.three",
            level: DiagnosticLevel::Error,
            summary: "Third.",
            fix: "Fix three.",
        },
    ];
    let md = tessryn_registry::diagnostics_markdown(&docs);
    assert!(md.starts_with("# Diagnostic codes\n"));
    assert_eq!(md.matches("\n## `").count(), 2, "{md}");
    assert!(md.contains("\n## `alpha`\n") && md.contains("\n## `beta`\n"));
    assert!(md.contains("| `alpha.two` | warning | Second. | Fix two. |\n"));
    let beta = md.find("## `beta`").unwrap();
    assert!(md.find("`alpha.two`").unwrap() < beta && md.find("`beta.three`").unwrap() > beta);
    assert_eq!(md.matches("| `").count(), 3);
}

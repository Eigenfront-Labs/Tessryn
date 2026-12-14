//! Engine edges the geometry tests don't reach: tree bookkeeping, exactly what each
//! pass reports, every modifier and container on its own, and the warnings each gives.

use std::collections::BTreeSet;

use tessryn_layout::{
    Arrange, Constraints, CrossAlign, FixedAdvance, LayoutPass, LayoutSpec, LayoutTree, Linear,
    Modifier, TextMeasurer, TextStyle,
};
use tessryn_types::{Arena, Insets, NodeId, Size};

const TEXT: FixedAdvance = FixedAdvance { advance: 0.5 };

fn ids(n: usize) -> Vec<NodeId> {
    let mut arena: Arena<(), NodeId> = Arena::new();
    (0..n).map(|_| arena.insert(())).collect()
}

/// A root with `children` under it, each with its spec.
fn tree(root: LayoutSpec, children: Vec<LayoutSpec>) -> (LayoutTree, Vec<NodeId>) {
    let n = ids(children.len() + 1);
    let mut t = LayoutTree::new();
    t.insert(n[0], None);
    t.set_spec(n[0], root);
    for (i, spec) in children.into_iter().enumerate() {
        t.insert(n[i + 1], Some(n[0]));
        t.set_spec(n[i + 1], spec);
    }
    t.set_children(n[0], n[1..].to_vec());
    (t, n)
}

fn loose(w: f32, h: f32) -> Constraints {
    Constraints::loose(Size::new(w, h)).unwrap()
}

fn column(spacing: f32, arrange: Arrange) -> LayoutSpec {
    LayoutSpec::column(Linear {
        spacing,
        arrange,
        cross: CrossAlign::Start,
    })
}

fn size(t: &LayoutTree, id: NodeId) -> Size {
    t.geometry(id).unwrap().size
}

fn y(t: &LayoutTree, id: NodeId) -> f32 {
    t.world_bounds(id).unwrap().origin.y
}

fn codes(pass: &LayoutPass) -> Vec<&'static str> {
    pass.diagnostics.iter().map(|d| d.code).collect()
}

fn set(ids: &[NodeId]) -> BTreeSet<String> {
    ids.iter().map(ToString::to_string).collect()
}

#[test]
fn the_tree_tracks_membership_and_specs() {
    let mut t = LayoutTree::new();
    assert!(t.is_empty());
    let n = ids(3);
    t.insert(n[0], None);
    t.insert(n[1], Some(n[0]));
    t.insert(n[2], Some(n[0]));
    t.set_children(n[0], vec![n[1], n[2]]);
    assert!(!t.is_empty() && t.len() == 3 && t.contains(n[1]));
    let spec = LayoutSpec::spacer().height(5.0);
    t.set_spec(n[2], spec.clone());
    assert_eq!(t.spec(n[2]), Some(&spec));
    assert_ne!(LayoutSpec::spacer(), LayoutSpec::default());

    t.remove(n[1]);
    assert!(!t.contains(n[1]) && t.contains(n[2]) && t.len() == 2);
    assert_eq!(t.spec(n[1]), None);
    t.set_spec(n[0], column(0.0, Arrange::Start));
    t.layout(n[0], loose(100.0, 100.0), &TEXT);
    assert_eq!(y(&t, n[2]), 0.0, "the sibling moved up into the gap");
    assert_eq!(
        size(&t, n[0]),
        Size::new(0.0, 5.0),
        "the parent forgot the removed child"
    );
}

#[test]
fn columns_size_to_their_content_and_gaps_under_loose_constraints() {
    let five = || LayoutSpec::spacer().size(8.0, 5.0);
    let (mut t, n) = tree(column(10.0, Arrange::Start), vec![five(), five(), five()]);
    t.layout(n[0], loose(100.0, 1000.0), &TEXT);
    assert_eq!(
        size(&t, n[0]),
        Size::new(8.0, 35.0),
        "3 x 5 plus 2 gaps of 10"
    );
    assert_eq!([y(&t, n[1]), y(&t, n[2]), y(&t, n[3])], [0.0, 15.0, 30.0]);
}

#[test]
fn weighted_children_add_their_share_to_the_size() {
    let (mut t, n) = tree(
        column(0.0, Arrange::Start),
        vec![
            LayoutSpec::spacer().height(1.0),
            LayoutSpec::spacer().weight(1.0),
        ],
    );
    t.layout(n[0], loose(50.0, 100.0), &TEXT);
    assert_eq!(size(&t, n[2]).height, 99.0);
    assert_eq!(size(&t, n[0]).height, 100.0, "1 fixed + 99 weighted");
}

#[test]
fn space_between_with_no_children_lays_out() {
    let (mut t, n) = tree(column(0.0, Arrange::SpaceBetween), vec![]);
    t.layout(n[0], loose(10.0, 10.0), &TEXT);
    assert_eq!(size(&t, n[0]), Size::ZERO);
}

#[test]
fn padding_shifts_the_baseline_and_min_size_raises_the_size() {
    let style = TextStyle {
        size: 10.0,
        line_height: 1.0,
    };
    let (mut t, n) = tree(
        column(0.0, Arrange::Start),
        vec![
            LayoutSpec::text("hi", style),
            LayoutSpec::text("hi", style).padding(Insets {
                top: 7.0,
                ..Insets::default()
            }),
            LayoutSpec::spacer().with(Modifier::MinSize {
                width: 30.0,
                height: 40.0,
            }),
        ],
    );
    t.layout(n[0], loose(200.0, 200.0), &TEXT);
    let base = |id| t.geometry(id).unwrap().baseline.unwrap();
    assert_eq!(base(n[2]) - base(n[1]), 7.0);
    assert_eq!(size(&t, n[3]), Size::new(30.0, 40.0));
}

#[test]
fn a_scroll_measures_its_content_with_no_minimum_height() {
    let (mut t, n) = tree(
        LayoutSpec::scroll(0.0).size(200.0, 100.0),
        vec![LayoutSpec::spacer()],
    );
    t.layout(n[0], loose(500.0, 500.0), &TEXT);
    assert_eq!(size(&t, n[1]).height, 0.0);
}

#[test]
fn lazy_columns_are_as_tall_as_all_their_rows() {
    let (mut t, n) = tree(LayoutSpec::lazy_column(10.0, 0, 100, 0.0), vec![]);
    let pass = t.layout(n[0], loose(50.0, 5000.0), &TEXT);
    assert_eq!(size(&t, n[0]), Size::new(50.0, 1000.0));
    assert!(codes(&pass).is_empty(), "{:?}", pass.diagnostics);
}

#[test]
fn each_warning_appears_only_when_it_applies() {
    let unbounded = Constraints::UNBOUNDED;
    let warn = |spec: LayoutSpec, c: Constraints| {
        let (mut t, n) = tree(spec, vec![]);
        codes(&t.layout(n[0], c, &TEXT))
    };
    assert_eq!(
        warn(LayoutSpec::spacer().fill_width(), unbounded),
        ["layout.fill-in-unbounded"]
    );
    assert!(warn(LayoutSpec::spacer().fill_width(), loose(10.0, 10.0)).is_empty());
    assert_eq!(
        warn(LayoutSpec::lazy_column(10.0, 0, 3, 0.0), unbounded),
        ["layout.scroll-unbounded"]
    );
    for style in [
        TextStyle {
            size: 0.0,
            line_height: 1.0,
        },
        TextStyle {
            size: 10.0,
            line_height: 0.0,
        },
    ] {
        assert_eq!(
            warn(LayoutSpec::text("x", style), loose(100.0, 100.0)),
            ["layout.invalid-text-style"],
            "{style:?}"
        );
    }
}

#[test]
fn a_word_that_exactly_fits_stays_on_the_line() {
    let style = TextStyle {
        size: 10.0,
        line_height: 1.0,
    };
    let m = TEXT.measure("ab cd", style, 25.0);
    assert_eq!((m.lines, m.size.width), (1, 25.0));
    assert_eq!(TEXT.measure("ab cd", style, 24.9).lines, 2);
}

#[test]
fn passes_report_exactly_what_resized_and_moved() {
    let (mut t, n) = tree(
        column(0.0, Arrange::Start),
        vec![
            LayoutSpec::spacer().size(10.0, 10.0),
            LayoutSpec::spacer().size(10.0, 10.0),
        ],
    );
    let c = loose(100.0, 100.0);
    t.layout(n[0], c, &TEXT);
    let idle = t.layout(n[0], c, &TEXT);
    assert_eq!(
        (idle.measured, idle.resized.len(), idle.moved.len()),
        (0, 0, 0)
    );

    t.set_spec(n[1], LayoutSpec::spacer().size(10.0, 20.0));
    let pass = t.layout(n[0], c, &TEXT);
    assert_eq!(set(&pass.resized), set(&[n[0], n[1]]));
    assert_eq!(set(&pass.moved), set(&[n[0], n[1], n[2]]));
    assert_eq!(
        pass.moved.len(),
        3,
        "no node listed twice: {:?}",
        pass.moved
    );
    assert_eq!(y(&t, n[2]), 20.0);
}

#[test]
fn marking_a_node_dirty_always_reaches_its_ancestors() {
    // A node attached by `insert` but not yet listed by its parent stays dirty after a
    // pass; marking it again must still dirty the parent.
    let n = ids(2);
    let mut t = LayoutTree::new();
    t.insert(n[0], None);
    t.insert(n[1], Some(n[0]));
    let c = loose(10.0, 10.0);
    t.layout(n[0], c, &TEXT);
    assert_eq!(t.layout(n[0], c, &TEXT).measured, 0);
    t.mark_dirty(n[1]);
    assert_eq!(
        t.layout(n[0], c, &TEXT).measured,
        1,
        "the parent is measured again"
    );
}

//! Deterministic geometry fixtures (PRD §7, gate M3): exact positions and sizes for each
//! layout kind and modifier, invalid input, measurement caching and hit testing.

use std::f32::consts::FRAC_PI_4;

use tessryn_layout::{
    Align2, Arrange, Constraints, CrossAlign, FixedAdvance, LayoutSpec, LayoutTree, Linear,
    TextStyle,
};
use tessryn_types::{Arena, Insets, NodeId, Point, Rect, Size, Transform};

/// Builds a tree from `(parent index, spec)` pairs; index 0 is the root.
fn tree(specs: Vec<(Option<usize>, LayoutSpec)>) -> (LayoutTree, Vec<NodeId>) {
    let mut arena: Arena<(), NodeId> = Arena::new();
    let ids: Vec<NodeId> = specs.iter().map(|_| arena.insert(())).collect();
    let mut t = LayoutTree::new();
    for (i, (parent, spec)) in specs.iter().enumerate() {
        t.insert(ids[i], parent.map(|p| ids[p]));
        t.set_spec(ids[i], spec.clone());
    }
    for (i, _) in specs.iter().enumerate() {
        let children = specs
            .iter()
            .enumerate()
            .filter(|(_, (p, _))| *p == Some(i))
            .map(|(c, _)| ids[c])
            .collect();
        t.set_children(ids[i], children);
    }
    (t, ids)
}

fn tight(w: f32, h: f32) -> Constraints {
    Constraints::tight(Size::new(w, h)).unwrap()
}

fn loose(w: f32, h: f32) -> Constraints {
    Constraints::loose(Size::new(w, h)).unwrap()
}

fn bounds(t: &LayoutTree, id: NodeId) -> Rect {
    t.world_bounds(id).unwrap()
}

const TEXT: FixedAdvance = FixedAdvance { advance: 0.5 };

#[test]
fn column_with_padding_spacing_and_centred_children() {
    let (mut t, id) = tree(vec![
        (
            None,
            LayoutSpec::column(Linear {
                spacing: 10.0,
                arrange: Arrange::Start,
                cross: CrossAlign::Center,
            })
            .padding(Insets::all(20.0)),
        ),
        (Some(0), LayoutSpec::spacer().size(100.0, 50.0)),
        (Some(0), LayoutSpec::spacer().size(200.0, 30.0)),
    ]);
    let pass = t.layout(id[0], tight(300.0, 400.0), &TEXT);
    assert!(pass.diagnostics.is_empty());
    assert_eq!(bounds(&t, id[0]), Rect::new(0.0, 0.0, 300.0, 400.0));
    assert_eq!(bounds(&t, id[1]), Rect::new(100.0, 20.0, 100.0, 50.0));
    assert_eq!(bounds(&t, id[2]), Rect::new(50.0, 80.0, 200.0, 30.0));
}

#[test]
fn modifier_order_matters() {
    let (mut a, ia) = tree(vec![(
        None,
        LayoutSpec::spacer()
            .padding(Insets::all(10.0))
            .size(100.0, 100.0),
    )]);
    a.layout(ia[0], loose(500.0, 500.0), &TEXT);
    assert_eq!(
        a.geometry(ia[0]).unwrap().size,
        Size::new(120.0, 120.0),
        "padding outside a 100x100 box"
    );

    let (mut b, ib) = tree(vec![
        (
            None,
            LayoutSpec::boxed(Align2::TOP_LEFT)
                .size(100.0, 100.0)
                .padding(Insets::all(10.0)),
        ),
        (Some(0), LayoutSpec::spacer().fill_width().fill_height()),
    ]);
    b.layout(ib[0], loose(500.0, 500.0), &TEXT);
    assert_eq!(
        b.geometry(ib[0]).unwrap().size,
        Size::new(100.0, 100.0),
        "padding inside a 100x100 box"
    );
    assert_eq!(bounds(&b, ib[1]), Rect::new(10.0, 10.0, 80.0, 80.0));
}

#[test]
fn row_weights_share_the_leftover_space() {
    let (mut t, id) = tree(vec![
        (
            None,
            LayoutSpec::row(Linear {
                spacing: 0.0,
                arrange: Arrange::Start,
                cross: CrossAlign::Stretch,
            }),
        ),
        (Some(0), LayoutSpec::spacer().width(60.0)),
        (Some(0), LayoutSpec::spacer().weight(1.0)),
        (Some(0), LayoutSpec::spacer().weight(2.0)),
    ]);
    t.layout(id[0], tight(300.0, 40.0), &TEXT);
    assert_eq!(bounds(&t, id[1]), Rect::new(0.0, 0.0, 60.0, 40.0));
    assert_eq!(bounds(&t, id[2]), Rect::new(60.0, 0.0, 80.0, 40.0));
    assert_eq!(bounds(&t, id[3]), Rect::new(140.0, 0.0, 160.0, 40.0));
}

#[test]
fn arrangements_and_box_alignment() {
    for (arrange, xs) in [
        (Arrange::Start, [0.0, 20.0, 40.0]),
        (Arrange::Center, [70.0, 90.0, 110.0]),
        (Arrange::End, [140.0, 160.0, 180.0]),
        (Arrange::SpaceBetween, [0.0, 90.0, 180.0]),
    ] {
        let (mut t, id) = tree(vec![
            (
                None,
                LayoutSpec::row(Linear {
                    spacing: 0.0,
                    arrange,
                    cross: CrossAlign::End,
                }),
            ),
            (Some(0), LayoutSpec::spacer().size(20.0, 10.0)),
            (Some(0), LayoutSpec::spacer().size(20.0, 10.0)),
            (Some(0), LayoutSpec::spacer().size(20.0, 10.0)),
        ]);
        t.layout(id[0], tight(200.0, 50.0), &TEXT);
        let got: Vec<f32> = id[1..].iter().map(|n| bounds(&t, *n).origin.x).collect();
        assert_eq!(got, xs, "{arrange:?}");
        assert_eq!(bounds(&t, id[1]).origin.y, 40.0, "cross end");
    }
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::boxed(Align2::CENTER)),
        (Some(0), LayoutSpec::spacer().size(40.0, 20.0)),
    ]);
    t.layout(id[0], tight(100.0, 100.0), &TEXT);
    assert_eq!(bounds(&t, id[1]), Rect::new(30.0, 40.0, 40.0, 20.0));
}

#[test]
fn text_is_measured_wrapped_and_baseline_aligned() {
    let style = TextStyle {
        size: 10.0,
        line_height: 1.5,
    };
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::row(Linear::default())),
        (Some(0), LayoutSpec::text("Buy oat milk", style)),
    ]);
    t.layout(id[0], loose(1000.0, 100.0), &TEXT);
    let g = t.geometry(id[1]).unwrap();
    assert_eq!(g.size, Size::new(60.0, 15.0));
    assert_eq!(g.baseline, Some(12.0));
    assert_eq!(
        t.geometry(id[0]).unwrap().baseline,
        Some(12.0),
        "the row takes its text's baseline"
    );

    t.set_spec(id[1], LayoutSpec::text("Buy oat milk", style).width(40.0));
    t.layout(id[0], loose(1000.0, 100.0), &TEXT);
    assert_eq!(
        t.geometry(id[1]).unwrap().size,
        Size::new(40.0, 30.0),
        "\"Buy oat\" and \"milk\" on two lines"
    );
}

#[test]
fn fractional_positions_are_not_rounded() {
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::row(Linear::default())),
        (Some(0), LayoutSpec::spacer().weight(1.0)),
        (Some(0), LayoutSpec::spacer().weight(1.0)),
        (Some(0), LayoutSpec::spacer().weight(1.0)),
    ]);
    t.layout(id[0], tight(100.0, 10.0), &TEXT);
    let x = bounds(&t, id[2]).origin.x;
    assert!(
        (x - 100.0 / 3.0).abs() < 1e-4 && x.fract() != 0.0,
        "kept as {x}"
    );
}

#[test]
fn invalid_layouts_are_diagnosed_and_fall_back() {
    assert!(Constraints::new(0.0, f32::NAN, 0.0, 1.0).is_err());
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::column(Linear::default())),
        (Some(0), LayoutSpec::spacer().weight(1.0)),
        (Some(0), LayoutSpec::spacer().fill_height()),
        (Some(0), LayoutSpec::spacer().size(f32::NAN, -5.0)),
        (Some(0), LayoutSpec::scroll(0.0)),
        (
            Some(0),
            LayoutSpec::text(
                "x",
                TextStyle {
                    size: 0.0,
                    line_height: 1.0,
                },
            ),
        ),
    ]);
    let pass = t.layout(id[0], Constraints::UNBOUNDED, &TEXT);
    let codes: Vec<_> = pass.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(
        codes,
        [
            "layout.weight-in-unbounded",
            "layout.fill-in-unbounded",
            "layout.invalid-modifier",
            "layout.invalid-modifier",
            "layout.scroll-unbounded",
            "layout.invalid-text-style",
        ]
    );
    assert_eq!(
        t.geometry(id[3]).unwrap().size,
        Size::ZERO,
        "invalid sizes are ignored"
    );
}

#[test]
fn only_changed_paths_are_measured_again() {
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::column(Linear::default())),
        (Some(0), LayoutSpec::row(Linear::default())),
        (Some(1), LayoutSpec::spacer().size(10.0, 10.0)),
        (Some(1), LayoutSpec::spacer().size(10.0, 10.0)),
        (Some(0), LayoutSpec::row(Linear::default())),
        (Some(4), LayoutSpec::spacer().size(10.0, 10.0)),
    ]);
    let c = loose(400.0, 400.0);
    assert_eq!(t.layout(id[0], c, &TEXT).measured, 6);
    assert_eq!(t.layout(id[0], c, &TEXT).measured, 0, "nothing changed");

    t.set_spec(id[2], LayoutSpec::spacer().size(10.0, 10.0));
    assert_eq!(
        t.layout(id[0], c, &TEXT).measured,
        0,
        "an equal spec changes nothing"
    );

    t.set_spec(id[2], LayoutSpec::spacer().size(30.0, 10.0));
    let pass = t.layout(id[0], c, &TEXT);
    assert_eq!(
        pass.measured, 3,
        "the leaf, its row and the column; the sibling and the other row are reused"
    );
    assert!(pass.moved.contains(&id[3]), "the sibling moved right");
    assert!(!pass.moved.contains(&id[5]), "the other row didn't move");
    assert_eq!(bounds(&t, id[3]).origin.x, 30.0);
}

#[test]
fn hit_tests_follow_rotation_scale_and_clipping() {
    // A 100x100 square, rotated 45 degrees about its top-left and moved right, so it is a
    // diamond with its top corner at (100, 0).
    let rotated = LayoutSpec::spacer()
        .size(100.0, 100.0)
        .transform(Transform::rotate(FRAC_PI_4))
        .offset(100.0, 0.0);
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::boxed(Align2::TOP_LEFT)),
        (Some(0), rotated),
    ]);
    t.layout(id[0], tight(300.0, 300.0), &TEXT);
    let any = |_| true;
    assert_eq!(
        t.hit_test(id[0], Point::new(100.0, 70.0), &any),
        Some(id[1]),
        "inside the diamond"
    );
    assert_eq!(
        t.hit_test(id[0], Point::new(40.0, 10.0), &any),
        Some(id[0]),
        "inside its bounding box but outside the diamond"
    );
    let b = bounds(&t, id[1]);
    assert!(
        (b.origin.x - (100.0 - 70.710_68)).abs() < 1e-3
            && (b.size.height - 141.421_36).abs() < 1e-3
    );

    let scaled = LayoutSpec::spacer()
        .size(10.0, 10.0)
        .transform(Transform::scale(4.0, 4.0));
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::boxed(Align2::TOP_LEFT)),
        (Some(0), scaled),
    ]);
    t.layout(id[0], tight(100.0, 100.0), &TEXT);
    assert_eq!(
        t.hit_test(id[0], Point::new(35.0, 35.0), &any),
        Some(id[1]),
        "scaled to 40x40 on screen"
    );

    // A child that overflows its parent is hit outside the parent, unless the parent clips.
    for (clip, expect_child) in [(false, true), (true, false)] {
        let parent = if clip {
            LayoutSpec::boxed(Align2::TOP_LEFT).size(50.0, 50.0).clip()
        } else {
            LayoutSpec::boxed(Align2::TOP_LEFT).size(50.0, 50.0)
        };
        let (mut t, id) = tree(vec![
            (None, LayoutSpec::boxed(Align2::TOP_LEFT)),
            (Some(0), parent),
            (
                Some(1),
                LayoutSpec::spacer().size(10.0, 10.0).offset(60.0, 0.0),
            ),
        ]);
        t.layout(id[0], tight(200.0, 200.0), &TEXT);
        let hit = t.hit_test(id[0], Point::new(65.0, 5.0), &any);
        assert_eq!(hit == Some(id[2]), expect_child, "clip = {clip}");
    }

    let only_leaves = |n: NodeId| n != id[0];
    assert_eq!(
        t.hit_test(id[0], Point::new(190.0, 190.0), &only_leaves),
        None,
        "the filter skips nodes"
    );
}

#[test]
fn later_children_are_on_top() {
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::boxed(Align2::TOP_LEFT)),
        (Some(0), LayoutSpec::spacer().size(50.0, 50.0)),
        (Some(0), LayoutSpec::spacer().size(50.0, 50.0)),
    ]);
    t.layout(id[0], tight(100.0, 100.0), &TEXT);
    assert_eq!(
        t.hit_test(id[0], Point::new(10.0, 10.0), &|_| true),
        Some(id[2])
    );
}

#[test]
fn scroll_and_lazy_column_positions() {
    let (mut t, id) = tree(vec![
        (None, LayoutSpec::scroll(500.0)),
        (Some(0), LayoutSpec::spacer().size(100.0, 300.0)),
    ]);
    t.layout(id[0], tight(100.0, 200.0), &TEXT);
    assert_eq!(
        bounds(&t, id[1]).origin.y,
        -100.0,
        "the offset is clamped to the 100 units of overflow"
    );

    let (mut t, id) = tree(vec![
        (None, LayoutSpec::lazy_column(40.0, 10, 1000, 410.0)),
        (Some(0), LayoutSpec::spacer()),
        (Some(0), LayoutSpec::spacer()),
    ]);
    t.layout(id[0], tight(320.0, 120.0), &TEXT);
    assert_eq!(
        bounds(&t, id[1]),
        Rect::new(0.0, -10.0, 320.0, 40.0),
        "row 10 starts at 400, scrolled by 410"
    );
    assert_eq!(bounds(&t, id[2]), Rect::new(0.0, 30.0, 320.0, 40.0));
    assert_eq!(
        t.hit_test(id[0], Point::new(5.0, 125.0), &|_| true),
        None,
        "rows below the viewport are clipped"
    );
}

//! The smaller public helpers on their own: constraint arithmetic, modifier
//! queries, explicit invalidation and world transforms.

use tessryn_layout::{Constraints, FixedAdvance, LayoutSpec, LayoutTree, Linear, Modifier};
use tessryn_types::{Arena, Insets, NodeId, Point, Size, Transform};

const TEXT: FixedAdvance = FixedAdvance { advance: 0.5 };

fn c(min_w: f32, max_w: f32, min_h: f32, max_h: f32) -> Constraints {
    Constraints::new(min_w, max_w, min_h, max_h).unwrap()
}

fn limits(k: &Constraints) -> [f32; 4] {
    [k.min_width(), k.max_width(), k.min_height(), k.max_height()]
}

#[test]
fn invalid_constraints_are_refused_with_a_reason() {
    for (args, reason) in [
        ((f32::NAN, 1.0, 0.0, 1.0), "NaN"),
        ((-1.0, 1.0, 0.0, 1.0), "negative"),
        ((f32::INFINITY, f32::INFINITY, 0.0, 1.0), "infinite"),
        ((0.0, 1.0, 5.0, 2.0), "below the minimum"),
    ] {
        let err = Constraints::new(args.0, args.1, args.2, args.3).unwrap_err();
        assert!(err.to_string().contains(reason), "{args:?}: {err}");
    }
    assert!(
        Constraints::new(0.0, f32::INFINITY, 3.0, 3.0).is_ok(),
        "infinite maximum is fine"
    );
}

#[test]
fn bounded_means_a_finite_maximum() {
    let k = c(0.0, 100.0, 0.0, f32::INFINITY);
    assert!(k.has_bounded_width() && !k.has_bounded_height());
    assert!(!Constraints::UNBOUNDED.has_bounded_width());
    assert!(!Constraints::UNBOUNDED.has_bounded_height());
}

#[test]
fn loosen_drops_minimums_and_keeps_maximums() {
    assert_eq!(
        limits(&c(10.0, 50.0, 20.0, 60.0).loosen()),
        [0.0, 50.0, 0.0, 60.0]
    );
}

#[test]
fn at_least_raises_minimums_but_never_past_the_maximum() {
    let k = c(10.0, 50.0, 20.0, 60.0);
    assert_eq!(
        limits(&k.at_least(30.0, 5.0)),
        [30.0, 50.0, 20.0, 60.0],
        "5 is below the min"
    );
    assert_eq!(
        limits(&k.at_least(500.0, 500.0)),
        [50.0, 50.0, 60.0, 60.0],
        "capped at the max"
    );
    let open = Constraints::UNBOUNDED.at_least(44.0, 44.0);
    assert_eq!(limits(&open), [44.0, f32::INFINITY, 44.0, f32::INFINITY]);
}

#[test]
fn derived_constraints_always_stay_valid() {
    let k = c(10.0, 50.0, 20.0, 60.0);
    let derived = [
        k.loosen(),
        k.at_least(70.0, 0.0),
        k.deflate(Insets::all(100.0)),
        k.deflate(Insets::all(-5.0)),
        k.exact(Some(1.0), Some(999.0)),
        k.fill_width(),
        k.fill_height(),
        Constraints::UNBOUNDED.fill_width(),
    ];
    for d in derived {
        let [a, b, x, y] = limits(&d);
        assert!(
            Constraints::new(a, b, x, y).is_ok(),
            "{d:?} would be rejected if built directly"
        );
    }
}

#[test]
fn weight_value_takes_the_first_valid_weight() {
    assert_eq!(LayoutSpec::spacer().weight_value(), None);
    assert_eq!(LayoutSpec::spacer().weight(2.0).weight_value(), Some(2.0));
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(
            LayoutSpec::spacer().weight(bad).weight_value(),
            None,
            "{bad}"
        );
    }
    let skips_bad = LayoutSpec::spacer().weight(-3.0).weight(4.0);
    assert_eq!(
        skips_bad.weight_value(),
        Some(4.0),
        "an invalid weight is skipped"
    );
    let first = LayoutSpec::spacer().weight(1.0).with(Modifier::Weight(5.0));
    assert_eq!(first.weight_value(), Some(1.0));
}

#[test]
fn post_transform_applies_offsets_and_transforms_in_chain_order() {
    assert_eq!(LayoutSpec::spacer().post_transform(), Transform::IDENTITY);
    let p = Point::new(1.0, 1.0);
    let move_then_scale = LayoutSpec::spacer()
        .offset(10.0, 0.0)
        .transform(Transform::scale(2.0, 2.0))
        .post_transform();
    assert_eq!(move_then_scale.apply(p), Point::new(22.0, 2.0));
    let scale_then_move = LayoutSpec::spacer()
        .transform(Transform::scale(2.0, 2.0))
        .offset(10.0, 0.0)
        .post_transform();
    assert_eq!(scale_then_move.apply(p), Point::new(12.0, 2.0));
    let ignores_size = LayoutSpec::spacer()
        .size(5.0, 5.0)
        .padding(Insets::all(3.0));
    assert_eq!(ignores_size.post_transform(), Transform::IDENTITY);
}

/// root column → row → two leaves, plus a second leaf under root. The sixth ID
/// comes from the same arena but is never added, so it's truly unknown to the tree.
fn tree() -> (LayoutTree, Vec<NodeId>) {
    let mut arena: Arena<(), NodeId> = Arena::new();
    let id: Vec<NodeId> = (0..6).map(|_| arena.insert(())).collect();
    let mut t = LayoutTree::new();
    let parents = [None, Some(0), Some(1), Some(1), Some(0)];
    let specs = [
        LayoutSpec::column(Linear::default()),
        LayoutSpec::row(Linear::default()).offset(5.0, 7.0),
        LayoutSpec::spacer().size(10.0, 10.0),
        LayoutSpec::spacer()
            .size(10.0, 10.0)
            .transform(Transform::scale(2.0, 2.0)),
        LayoutSpec::spacer().size(10.0, 10.0),
    ];
    for i in 0..5 {
        t.insert(id[i], parents[i].map(|p: usize| id[p]));
        t.set_spec(id[i], specs[i].clone());
    }
    t.set_children(id[0], vec![id[1], id[4]]);
    t.set_children(id[1], vec![id[2], id[3]]);
    (t, id)
}

#[test]
fn mark_dirty_remeasures_the_node_and_its_ancestors_only() {
    let (mut t, id) = tree();
    let k = c(0.0, 400.0, 0.0, 400.0);
    assert_eq!(t.layout(id[0], k, &TEXT).measured, 5);
    assert_eq!(t.layout(id[0], k, &TEXT).measured, 0);
    t.mark_dirty(id[2]);
    assert_eq!(t.layout(id[0], k, &TEXT).measured, 3, "leaf, row, column");
    t.mark_dirty(id[4]);
    assert_eq!(t.layout(id[0], k, &TEXT).measured, 2, "leaf and column");
    t.mark_dirty(id[5]);
    assert_eq!(
        t.layout(id[0], k, &TEXT).measured,
        0,
        "an unknown ID changes nothing"
    );
}

#[test]
fn invalidate_all_remeasures_everything_once() {
    let (mut t, id) = tree();
    let k = c(0.0, 400.0, 0.0, 400.0);
    t.layout(id[0], k, &TEXT);
    t.invalidate_all();
    assert_eq!(t.len(), 5);
    assert_eq!(t.layout(id[0], k, &TEXT).measured, 5);
    assert_eq!(t.layout(id[0], k, &TEXT).measured, 0);
}

#[test]
fn world_transform_chains_every_ancestor_and_matches_world_bounds() {
    let (mut t, id) = tree();
    t.layout(id[0], c(0.0, 400.0, 0.0, 400.0), &TEXT);
    assert_eq!(t.world_transform(id[0]), Some(Transform::IDENTITY));
    let row = t.world_transform(id[1]).unwrap();
    assert_eq!(
        row.apply(Point::ZERO),
        Point::new(5.0, 7.0),
        "the row's offset"
    );
    for &n in &id[..5] {
        let w = t.world_transform(n).unwrap();
        let g = t.geometry(n).unwrap();
        let corner = w.apply(Point::new(g.size.width, g.size.height));
        let b = t.world_bounds(n).unwrap();
        assert!(
            (corner.x - b.max_x()).abs() < 1e-4 && (corner.y - b.max_y()).abs() < 1e-4,
            "{n}: {corner:?} vs {b:?}"
        );
    }
    let scaled = t.world_bounds(id[3]).unwrap();
    assert_eq!(
        scaled.size,
        Size::new(20.0, 20.0),
        "the leaf's 2x transform shows in world space"
    );
    assert_eq!(t.world_transform(id[5]), None, "not in the tree");
}

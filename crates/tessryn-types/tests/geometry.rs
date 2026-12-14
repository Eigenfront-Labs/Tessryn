//! Geometry laws, checked on fixed seeds so a failure always reproduces.
//!
//! Each test states a property that must hold for every input (union contains
//! both rectangles, a point is in the intersection exactly when it's in both, a
//! transform followed by its inverse is the identity) and checks it on a few
//! hundred generated cases, plus the edge cases written out by hand.

use tessryn_types::{Insets, Point, Rect, Size, Transform};

/// A small deterministic generator (SplitMix64), so the tests need no new dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value in `[lo, hi)`, on a grid of 1/8 so sums are exact in f32.
    fn f(&mut self, lo: f32, hi: f32) -> f32 {
        let steps = ((hi - lo) * 8.0) as u64;
        lo + (self.next() % steps) as f32 / 8.0
    }

    fn rect(&mut self) -> Rect {
        Rect::new(
            self.f(-50.0, 50.0),
            self.f(-50.0, 50.0),
            self.f(0.0, 40.0),
            self.f(0.0, 40.0),
        )
    }

    fn point(&mut self) -> Point {
        Point::new(self.f(-60.0, 100.0), self.f(-60.0, 100.0))
    }
}

const SEEDS: u64 = 300;

fn covers(outer: &Rect, inner: &Rect) -> bool {
    inner.is_empty()
        || (outer.origin.x <= inner.origin.x
            && outer.origin.y <= inner.origin.y
            && outer.max_x() >= inner.max_x()
            && outer.max_y() >= inner.max_y())
}

fn close(a: Point, b: Point, tol: f32) -> bool {
    (a.x - b.x).abs() <= tol && (a.y - b.y).abs() <= tol
}

#[test]
fn edges_follow_origin_and_size() {
    let r = Rect::new(-3.0, 4.0, 10.0, 2.5);
    assert_eq!((r.max_x(), r.max_y()), (7.0, 6.5));
    assert_eq!(
        Rect::from_size(Size::new(5.0, 6.0)),
        Rect::new(0.0, 0.0, 5.0, 6.0)
    );
    assert_eq!(
        r.corners(),
        [
            Point::new(-3.0, 4.0),
            Point::new(7.0, 4.0),
            Point::new(7.0, 6.5),
            Point::new(-3.0, 6.5),
        ],
        "clockwise from the top-left"
    );
}

#[test]
fn empty_means_no_area_including_nan_and_negative_sizes() {
    assert!(Rect::default().is_empty());
    assert!(Rect::new(0.0, 0.0, 0.0, 10.0).is_empty());
    assert!(Rect::new(0.0, 0.0, 10.0, -1.0).is_empty());
    assert!(Rect::new(0.0, 0.0, 10.0, 0.0).is_empty(), "zero height");
    assert!(Rect::new(0.0, 0.0, f32::NAN, 10.0).is_empty());
    assert!(!Rect::new(0.0, 0.0, 0.125, 0.125).is_empty());
}

#[test]
fn contains_is_half_open_so_neighbours_never_share_a_point() {
    let left = Rect::new(0.0, 0.0, 10.0, 10.0);
    let right = Rect::new(10.0, 0.0, 10.0, 10.0);
    for y in [0.0, 5.0, 9.875] {
        let edge = Point::new(10.0, y);
        assert!(
            !left.contains(edge) && right.contains(edge),
            "edge at y={y}"
        );
    }
    assert!(
        !left.contains(Point::new(5.0, 10.0)),
        "bottom edge is outside"
    );
    assert!(
        !Rect::new(0.0, 0.0, 0.0, 0.0).contains(Point::ZERO),
        "empty contains nothing"
    );
}

#[test]
fn union_is_the_smallest_cover_and_ignores_empty_rects() {
    let empty = Rect::new(500.0, 500.0, 0.0, 3.0);
    let mut rng = Rng(1);
    for seed in 0..SEEDS {
        let (a, b) = (rng.rect(), rng.rect());
        let u = a.union(&b);
        assert!(
            covers(&u, &a) && covers(&u, &b),
            "seed {seed}: {u:?} misses {a:?} or {b:?}"
        );
        if a.is_empty() && b.is_empty() {
            // Nothing to cover: any empty rect is a correct answer.
            assert!(u.is_empty() && b.union(&a).is_empty(), "seed {seed}: {u:?}");
            continue;
        }
        assert_eq!(u, b.union(&a), "seed {seed}: union isn't symmetric");
        if !a.is_empty() {
            assert_eq!(
                a.union(&empty),
                a,
                "seed {seed}: an empty rect moved the union"
            );
            assert_eq!(empty.union(&a), a, "seed {seed}");
        }
        if !a.is_empty() && !b.is_empty() {
            // Smallest: every edge of the union is an edge of a or b.
            let xs = [a.origin.x, b.origin.x];
            let rs = [a.max_x(), b.max_x()];
            assert!(
                xs.contains(&u.origin.x) && rs.contains(&u.max_x()),
                "seed {seed}: {u:?}"
            );
            let ys = [a.origin.y, b.origin.y];
            let bs = [a.max_y(), b.max_y()];
            assert!(
                ys.contains(&u.origin.y) && bs.contains(&u.max_y()),
                "seed {seed}: {u:?}"
            );
        }
    }
}

#[test]
fn a_point_is_in_the_intersection_exactly_when_it_is_in_both() {
    let mut rng = Rng(2);
    for seed in 0..SEEDS {
        let (a, b) = (rng.rect(), rng.rect());
        let i = a.intersection(&b);
        assert_eq!(
            i,
            b.intersection(&a),
            "seed {seed}: intersection isn't symmetric"
        );
        if let Some(i) = i {
            assert!(!i.is_empty(), "seed {seed}: Some(empty)");
            assert!(
                covers(&a, &i) && covers(&b, &i),
                "seed {seed}: {i:?} leaks out"
            );
        }
        for _ in 0..20 {
            let p = rng.point();
            let in_both = a.contains(p) && b.contains(p);
            let in_i = i.is_some_and(|i| i.contains(p));
            assert_eq!(
                in_both, in_i,
                "seed {seed}: {p:?} in {a:?} and {b:?}, overlap {i:?}"
            );
        }
    }
    let a = Rect::new(0.0, 0.0, 10.0, 10.0);
    assert_eq!(
        a.intersection(&Rect::new(10.0, 0.0, 5.0, 5.0)),
        None,
        "touching edges don't overlap"
    );
}

#[test]
fn inflate_grows_every_edge_and_reverses() {
    let mut rng = Rng(3);
    for seed in 0..SEEDS {
        let r = rng.rect();
        let by = rng.f(0.0, 8.0);
        let g = r.inflate(by);
        assert_eq!(g.origin.x, r.origin.x - by, "seed {seed}");
        assert_eq!(g.max_x(), r.max_x() + by, "seed {seed}");
        assert_eq!(g.max_y(), r.max_y() + by, "seed {seed}");
        assert_eq!(
            g.inflate(-by),
            r,
            "seed {seed}: inflate(-by) undoes inflate(by)"
        );
    }
}

#[test]
fn bounding_box_of_corners_is_the_rect() {
    let mut rng = Rng(4);
    for seed in 0..SEEDS {
        let r = rng.rect();
        assert_eq!(Rect::bounding(&r.corners()), r, "seed {seed}");
    }
    assert_eq!(Rect::bounding(&[]), Rect::default());
    assert_eq!(
        Rect::bounding(&[Point::new(2.0, 3.0)]),
        Rect::new(2.0, 3.0, 0.0, 0.0),
        "one point gives an empty rect at that point"
    );
}

#[test]
fn insets_sum_their_sides() {
    let i = Insets {
        left: 1.0,
        top: 2.0,
        right: 3.0,
        bottom: 4.0,
    };
    assert_eq!((i.horizontal(), i.vertical()), (4.0, 6.0));
    assert_eq!(
        Insets::all(5.0),
        Insets {
            left: 5.0,
            top: 5.0,
            right: 5.0,
            bottom: 5.0
        }
    );
    let s = Insets::symmetric(2.0, 7.0);
    assert_eq!((s.horizontal(), s.vertical()), (4.0, 14.0));
    assert_eq!(Insets::default().horizontal(), 0.0);
}

fn transform(rng: &mut Rng) -> Transform {
    let angle = rng.f(-3.0, 3.0);
    let (sx, sy) = (rng.f(0.25, 4.0), rng.f(0.25, 4.0));
    Transform::scale(sx, sy)
        .then(Transform::rotate(angle))
        .then(Transform::translate(rng.f(-50.0, 50.0), rng.f(-50.0, 50.0)))
}

#[test]
fn a_transform_then_its_inverse_returns_every_point() {
    let mut rng = Rng(5);
    for seed in 0..SEEDS {
        let t = transform(&mut rng);
        let inv = t
            .inverse()
            .unwrap_or_else(|| panic!("seed {seed}: {t:?} has no inverse"));
        for _ in 0..10 {
            let p = rng.point();
            assert!(close(inv.apply(t.apply(p)), p, 1e-2), "seed {seed}: {p:?}");
            assert!(close(t.apply(inv.apply(p)), p, 1e-2), "seed {seed}: {p:?}");
        }
    }
}

#[test]
fn composing_is_applying_in_order() {
    let mut rng = Rng(6);
    for seed in 0..SEEDS {
        let (a, b, c) = (
            transform(&mut rng),
            transform(&mut rng),
            transform(&mut rng),
        );
        let p = rng.point();
        let step = c.apply(b.apply(a.apply(p)));
        assert!(close(a.then(b).then(c).apply(p), step, 0.05), "seed {seed}");
        assert!(
            close(a.then(b.then(c)).apply(p), step, 0.05),
            "seed {seed}: not associative"
        );
        assert_eq!(
            a.then(Transform::IDENTITY),
            a,
            "seed {seed}: identity changed it"
        );
        assert_eq!(Transform::IDENTITY.then(a), a, "seed {seed}");
    }
    assert_eq!(Transform::default(), Transform::IDENTITY);
}

#[test]
fn rotation_keeps_distances_and_degenerate_transforms_have_no_inverse() {
    let mut rng = Rng(7);
    for seed in 0..SEEDS {
        let r = Transform::rotate(rng.f(-6.0, 6.0));
        let (p, q) = (rng.point(), rng.point());
        let d = |a: Point, b: Point| ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
        assert!(
            (d(r.apply(p), r.apply(q)) - d(p, q)).abs() < 1e-2,
            "seed {seed}"
        );
    }
    assert_eq!(Transform::scale(1.0, 0.0).inverse(), None);
    assert_eq!(
        Transform {
            m: [1.0, 2.0, 2.0, 4.0, 0.0, 0.0]
        }
        .inverse(),
        None,
        "collinear axes"
    );
    assert_eq!(
        Transform::scale(f32::INFINITY, 1.0).inverse(),
        None,
        "non-finite"
    );
    assert_eq!(
        Transform::translate(3.0, -4.0).apply(Point::ZERO),
        Point::new(3.0, -4.0)
    );
    assert_eq!(
        Point::new(1.0, 2.0) + Point::new(3.0, 4.0) - Point::new(1.0, 1.0),
        Point::new(3.0, 5.0)
    );
}

//! The generational arena that makes stale IDs safe, checked from outside the crate:
//! accessors, display and parsing, and a seeded model test that every live ID finds
//! its value and every removed ID finds nothing, however slots are reused.

use std::collections::HashMap;

use tessryn_types::{Arena, ArenaId, DiagnosticLevel, DuplicateKeys, ImageId, NodeId, RawId};

#[test]
fn ids_expose_their_slot_and_generation() {
    let mut arena: Arena<char, NodeId> = Arena::new();
    let (a, b) = (arena.insert('a'), arena.insert('b'));
    assert_eq!((a.raw().index(), a.raw().generation()), (0, 0));
    assert_eq!((b.raw().index(), b.raw().generation()), (1, 0));
    arena.remove(a);
    let c = arena.insert('c');
    assert_eq!(
        (c.raw().index(), c.raw().generation()),
        (0, 1),
        "same slot, next generation"
    );
}

#[test]
fn ids_display_and_node_ids_parse_back() {
    let mut nodes: Arena<(), NodeId> = Arena::new();
    let mut ids = Vec::new();
    for _ in 0..3 {
        let id = nodes.insert(());
        ids.push(id);
        nodes.remove(id);
    }
    let last = nodes.insert(());
    assert_eq!(last.to_string(), "n0v3");
    for id in ids.iter().chain([&last]) {
        assert_eq!(id.to_string().parse::<NodeId>(), Ok(*id), "{id}");
    }
    for bad in [
        "",
        "n",
        "n1",
        "nv1",
        "n1v",
        "x1v0",
        "n-1v0",
        "n1v0x",
        "n99999999999v0",
    ] {
        assert_eq!(bad.parse::<NodeId>(), Err(()), "{bad:?}");
    }
    let mut images: Arena<(), ImageId> = Arena::new();
    images.insert(());
    let img = images.insert(());
    assert_eq!(img.to_string(), "img1v0");
    assert_eq!(img.raw().to_string(), "1v0");
}

#[test]
fn get_mut_changes_only_a_live_value() {
    let mut arena: Arena<u32> = Arena::new();
    let a = arena.insert(1);
    *arena.get_mut(a).unwrap() += 41;
    assert_eq!(arena.get(a), Some(&42));
    arena.remove(a);
    let b = arena.insert(7);
    assert!(
        arena.get_mut(a).is_none(),
        "the old ID can't reach the new value"
    );
    assert_eq!(arena.get(b), Some(&7));
}

#[test]
fn counts_and_debug_output_follow_live_values() {
    let mut arena: Arena<&str> = Arena::default();
    assert!(arena.is_empty() && arena.retired_slots() == 0);
    assert_eq!(arena.len(), 0);
    let a = arena.insert("a");
    assert!(!arena.is_empty() && arena.contains(a));
    arena.remove(a);
    assert!(arena.is_empty() && !arena.contains(a));
    let shown = format!("{:?}", arena);
    assert!(
        shown.contains("Arena") && shown.contains("len: 0"),
        "{shown}"
    );
    let beyond = RawId::from_raw(Arena::<&str>::new().insert("x").raw());
    let empty: Arena<&str> = Arena::new();
    assert!(
        !empty.contains(beyond) && empty.get(beyond).is_none(),
        "no such slot"
    );
}

/// SplitMix64, so the model test is repeatable without a new dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[test]
fn random_inserts_and_removes_match_a_map_and_stale_ids_never_hit() {
    for seed in 0..200 {
        let mut rng = Rng(seed);
        let mut arena: Arena<u64, NodeId> = Arena::new();
        let mut live: HashMap<NodeId, u64> = HashMap::new();
        let mut dead: Vec<NodeId> = Vec::new();
        for step in 0..200 {
            if live.is_empty() || !rng.next().is_multiple_of(3) {
                let v = rng.next();
                let id = arena.insert(v);
                assert!(
                    live.insert(id, v).is_none(),
                    "seed {seed} step {step}: {id} handed out twice"
                );
            } else {
                let mut keys: Vec<_> = live.keys().copied().collect();
                keys.sort();
                let id = keys[(rng.next() % keys.len() as u64) as usize];
                assert_eq!(
                    arena.remove(id),
                    live.remove(&id),
                    "seed {seed} step {step}"
                );
                assert_eq!(arena.remove(id), None, "seed {seed}: removed twice");
                dead.push(id);
            }
            assert_eq!(arena.len(), live.len(), "seed {seed} step {step}");
            assert_eq!(arena.is_empty(), live.is_empty());
        }
        for (id, v) in &live {
            assert_eq!(arena.get(*id), Some(v), "seed {seed}: {id}");
            assert!(arena.contains(*id));
        }
        for id in &dead {
            assert!(
                arena.get(*id).is_none() && !arena.contains(*id),
                "seed {seed}: stale {id} hit"
            );
        }
        let mut seen: Vec<_> = arena.iter().map(|(id, v)| (id, *v)).collect();
        let mut want: Vec<_> = live.into_iter().collect();
        seen.sort();
        want.sort();
        assert_eq!(seen, want, "seed {seed}: iteration");
    }
}

#[test]
fn small_display_texts_are_stable() {
    assert_eq!(DiagnosticLevel::Error.as_str(), "error");
    assert_eq!(DiagnosticLevel::Warning.as_str(), "warning");
    let dup = DuplicateKeys {
        keys: vec!["a", "b"],
    };
    assert_eq!(
        dup.to_string(),
        r#"sibling keys must be unique; repeated: ["a", "b"]"#
    );
}

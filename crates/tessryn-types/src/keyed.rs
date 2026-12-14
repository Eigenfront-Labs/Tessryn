use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::Hash;

/// Where one child in the new list comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement<I> {
    /// An existing child with the same key keeps its identity, even if it moved.
    Keep(I),
    /// No existing child has this key, so a new one must be created.
    Create,
}

/// The result of matching new child keys against the current children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconciliation<I> {
    /// One entry per new key, in the new order.
    pub placements: Vec<Placement<I>>,
    /// Existing children whose keys are gone, in their old order. Their state must be
    /// disposed.
    pub removed: Vec<I>,
}

/// The new key list repeats keys, so children can't be matched by key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateKeys<K> {
    /// Each repeated key once, in order of first repeat.
    pub keys: Vec<K>,
}

impl<K: fmt::Debug> fmt::Display for DuplicateKeys<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sibling keys must be unique; repeated: {:?}", self.keys)
    }
}

impl<K: fmt::Debug> std::error::Error for DuplicateKeys<K> {}

/// Matches `new` keys against the `current` `(key, id)` children.
///
/// A child whose key appears in both lists is kept with its ID wherever it moves, so
/// state attached to the ID follows the key, not the position. Duplicate keys in `new`
/// are an error rather than a silent positional match (PRD §6.2).
pub fn reconcile<K, I>(current: &[(K, I)], new: &[K]) -> Result<Reconciliation<I>, DuplicateKeys<K>>
where
    K: Eq + Hash + Clone,
    I: Copy,
{
    let mut seen = HashSet::with_capacity(new.len());
    let mut repeated = Vec::new();
    for key in new {
        if !seen.insert(key) && !repeated.contains(key) {
            repeated.push(key.clone());
        }
    }
    if !repeated.is_empty() {
        return Err(DuplicateKeys { keys: repeated });
    }
    let mut by_key: HashMap<&K, I> = current.iter().map(|(k, id)| (k, *id)).collect();
    let placements = new
        .iter()
        .map(|k| by_key.remove(k).map_or(Placement::Create, Placement::Keep))
        .collect();
    let removed = current
        .iter()
        .filter(|(k, _)| by_key.contains_key(k))
        .map(|(_, id)| *id)
        .collect();
    Ok(Reconciliation {
        placements,
        removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorder_keeps_ids_with_their_keys() {
        let current = [("a", 1), ("b", 2), ("c", 3)];
        let r = reconcile(&current, &["c", "a", "b"]).unwrap();
        assert_eq!(
            r.placements,
            [Placement::Keep(3), Placement::Keep(1), Placement::Keep(2)]
        );
        assert!(r.removed.is_empty());
    }

    #[test]
    fn inserts_create_and_removals_are_reported() {
        let current = [("a", 1), ("b", 2), ("c", 3)];
        let r = reconcile(&current, &["b", "d"]).unwrap();
        assert_eq!(r.placements, [Placement::Keep(2), Placement::Create]);
        assert_eq!(r.removed, [1, 3]);
    }

    #[test]
    fn duplicate_keys_are_rejected() {
        let current: [(&str, u32); 0] = [];
        let err = reconcile(&current, &["a", "b", "a", "a", "b"]).unwrap_err();
        assert_eq!(err.keys, ["a", "b"]);
    }

    #[test]
    fn empty_lists() {
        let r = reconcile::<&str, u32>(&[("a", 1)], &[]).unwrap();
        assert!(r.placements.is_empty());
        assert_eq!(r.removed, [1]);
    }
}

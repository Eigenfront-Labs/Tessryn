//! Services an app receives instead of reaching for the OS, so tests can swap in
//! deterministic versions (PRD §18.5). Hosts provide real implementations.

use std::cell::RefCell;
use std::collections::BTreeMap;

/// Key-value storage for app data.
pub trait Storage {
    /// The value stored under `key`.
    fn get(&self, key: &str) -> Option<String>;
    /// Stores `value` under `key`, replacing any old value.
    fn put(&self, key: &str, value: String);
    /// Removes `key`.
    fn remove(&self, key: &str);
    /// Every key, sorted.
    fn keys(&self) -> Vec<String>;
}

/// Storage held in memory, in key order, for tests.
#[derive(Debug, Default)]
pub struct MemoryStorage {
    map: RefCell<BTreeMap<String, String>>,
}

impl MemoryStorage {
    /// Empty storage.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Storage for MemoryStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.map.borrow().get(key).cloned()
    }
    fn put(&self, key: &str, value: String) {
        self.map.borrow_mut().insert(key.to_owned(), value);
    }
    fn remove(&self, key: &str) {
        self.map.borrow_mut().remove(key);
    }
    fn keys(&self) -> Vec<String> {
        self.map.borrow().keys().cloned().collect()
    }
}

/// A small seeded random number generator (SplitMix64): the same seed always gives the
/// same sequence on every platform. Not for security.
#[derive(Debug, Clone)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    /// A generator starting from `seed`.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `0..n`. Returns 0 when `n` is 0.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rng_is_reproducible_and_matches_splitmix64() {
        let mut a = SeededRng::new(1234567);
        let mut b = SeededRng::new(1234567);
        let first: Vec<u64> = (0..5).map(|_| a.next_u64()).collect();
        assert_eq!(first, (0..5).map(|_| b.next_u64()).collect::<Vec<_>>());
        // Reference values for SplitMix64 seeded with 1234567.
        assert_eq!(first[0], 6457827717110365317);
        assert_eq!(first[1], 3203168211198807973);
        assert_ne!(SeededRng::new(1).next_u64(), SeededRng::new(2).next_u64());
        assert_eq!(a.below(0), 0);
        assert!((0..1000).all(|_| a.below(7) < 7));
    }

    #[test]
    fn memory_storage_keeps_keys_sorted() {
        let s = MemoryStorage::new();
        s.put("b", "2".into());
        s.put("a", "1".into());
        s.put("b", "3".into());
        assert_eq!(s.keys(), ["a", "b"]);
        assert_eq!(s.get("b").as_deref(), Some("3"));
        s.remove("a");
        assert_eq!((s.get("a"), s.keys()), (None, vec!["b".to_owned()]));
    }
}

use std::fmt;
use std::marker::PhantomData;

/// An untyped arena ID: a slot index and the slot's generation when the value was stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawId {
    index: u32,
    generation: u32,
}

impl RawId {
    /// The slot index.
    pub fn index(self) -> u32 {
        self.index
    }

    /// The slot generation the ID was issued for.
    pub fn generation(self) -> u32 {
        self.generation
    }
}

impl fmt::Display for RawId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}v{}", self.index, self.generation)
    }
}

/// A typed wrapper around [`RawId`], so IDs from different arenas can't be mixed up.
pub trait ArenaId: Copy {
    /// Wraps a raw ID.
    fn from_raw(raw: RawId) -> Self;
    /// The raw ID inside.
    fn raw(self) -> RawId;
}

impl ArenaId for RawId {
    fn from_raw(raw: RawId) -> Self {
        raw
    }
    fn raw(self) -> RawId {
        self
    }
}

/// The ID of a retained UI node: `NodeId(index, generation)` (PRD §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(RawId);

impl ArenaId for NodeId {
    fn from_raw(raw: RawId) -> Self {
        Self(raw)
    }
    fn raw(self) -> RawId {
        self.0
    }
}

/// The ID of an image resource. A removed image's ID never finds a replacement image
/// in the same slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageId(RawId);

impl ArenaId for ImageId {
    fn from_raw(raw: RawId) -> Self {
        Self(raw)
    }
    fn raw(self) -> RawId {
        self.0
    }
}

impl fmt::Display for ImageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "img{}", self.0)
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "n{}", self.0)
    }
}

impl std::str::FromStr for NodeId {
    type Err = ();

    /// Parses the [`Display`](fmt::Display) form, such as `n3v0`. The result may name a
    /// node that no longer exists; look it up to find out.
    fn from_str(s: &str) -> Result<Self, ()> {
        let (index, generation) = s
            .strip_prefix('n')
            .and_then(|r| r.split_once('v'))
            .ok_or(())?;
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        if !digits(index) || !digits(generation) {
            return Err(());
        }
        Ok(Self(RawId {
            index: index.parse().map_err(|_| ())?,
            generation: generation.parse().map_err(|_| ())?,
        }))
    }
}

enum Slot<T> {
    Occupied {
        generation: u32,
        value: T,
    },
    Vacant {
        generation: u32,
        next_free: Option<u32>,
    },
    /// The generation counter is exhausted. The slot is never reused, so no old ID can
    /// ever match it again.
    Retired,
}

/// A slot-reusing store whose IDs are checked against the slot's generation.
///
/// Lookups with a removed ID return `None`, even after the slot is reused.
pub struct Arena<T, I: ArenaId = RawId> {
    slots: Vec<Slot<T>>,
    free_head: Option<u32>,
    len: usize,
    retired: usize,
    _id: PhantomData<fn() -> I>,
}

impl<T, I: ArenaId> Default for Arena<T, I> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, I: ArenaId> fmt::Debug for Arena<T, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arena")
            .field("len", &self.len)
            .field("slots", &self.slots.len())
            .field("retired", &self.retired)
            .finish()
    }
}

impl<T, I: ArenaId> Arena<T, I> {
    /// An empty arena.
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_head: None,
            len: 0,
            retired: 0,
            _id: PhantomData,
        }
    }

    /// Stores a value and returns its ID.
    ///
    /// # Panics
    ///
    /// If the arena already has `u32::MAX` slots.
    pub fn insert(&mut self, value: T) -> I {
        self.len += 1;
        if let Some(index) = self.free_head {
            let slot = &mut self.slots[index as usize];
            let Slot::Vacant {
                generation,
                next_free,
            } = *slot
            else {
                unreachable!("free list points at an occupied or retired slot");
            };
            self.free_head = next_free;
            *slot = Slot::Occupied { generation, value };
            return I::from_raw(RawId { index, generation });
        }
        let index = u32::try_from(self.slots.len())
            .ok()
            .filter(|i| *i < u32::MAX)
            .expect("arena is full: u32::MAX slots");
        self.slots.push(Slot::Occupied {
            generation: 0,
            value,
        });
        I::from_raw(RawId {
            index,
            generation: 0,
        })
    }

    /// Removes and returns the value, or `None` if the ID is stale.
    pub fn remove(&mut self, id: I) -> Option<T> {
        let RawId { index, generation } = id.raw();
        let slot = self.slots.get_mut(index as usize)?;
        if !matches!(slot, Slot::Occupied { generation: g, .. } if *g == generation) {
            return None;
        }
        let next = match generation.checked_add(1) {
            Some(next_gen) => {
                let vacant = Slot::Vacant {
                    generation: next_gen,
                    next_free: self.free_head,
                };
                self.free_head = Some(index);
                vacant
            }
            None => {
                self.retired += 1;
                Slot::Retired
            }
        };
        self.len -= 1;
        match std::mem::replace(slot, next) {
            Slot::Occupied { value, .. } => Some(value),
            _ => unreachable!("checked above"),
        }
    }

    /// The value, or `None` if the ID is stale.
    pub fn get(&self, id: I) -> Option<&T> {
        let RawId { index, generation } = id.raw();
        match self.slots.get(index as usize)? {
            Slot::Occupied {
                generation: g,
                value,
            } if *g == generation => Some(value),
            _ => None,
        }
    }

    /// The value, mutably, or `None` if the ID is stale.
    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        let RawId { index, generation } = id.raw();
        match self.slots.get_mut(index as usize)? {
            Slot::Occupied {
                generation: g,
                value,
            } if *g == generation => Some(value),
            _ => None,
        }
    }

    /// Whether the ID still refers to a stored value.
    pub fn contains(&self, id: I) -> bool {
        self.get(id).is_some()
    }

    /// The number of stored values.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the arena holds no values.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Slots retired because their generation counter ran out.
    pub fn retired_slots(&self) -> usize {
        self.retired
    }

    /// The stored values with their IDs, in slot order.
    pub fn iter(&self) -> impl Iterator<Item = (I, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| match slot {
                Slot::Occupied { generation, value } => Some((
                    I::from_raw(RawId {
                        index: index as u32,
                        generation: *generation,
                    }),
                    value,
                )),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_ids_miss_after_the_slot_is_reused() {
        let mut arena: Arena<&str, NodeId> = Arena::new();
        let a = arena.insert("a");
        assert_eq!(arena.remove(a), Some("a"));
        let b = arena.insert("b");
        assert_eq!(a.raw().index(), b.raw().index(), "the slot is reused");
        assert_ne!(a, b);
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.get_mut(a), None);
        assert_eq!(arena.remove(a), None);
        assert_eq!(arena.get(b), Some(&"b"));
    }

    #[test]
    fn exhausted_generations_retire_the_slot() {
        let mut arena: Arena<u8> = Arena::new();
        let first = arena.insert(1);
        // Fast-forward the slot to its last generation.
        arena.slots[0] = Slot::Occupied {
            generation: u32::MAX,
            value: 1,
        };
        let last = RawId {
            index: 0,
            generation: u32::MAX,
        };
        assert_eq!(arena.remove(last), Some(1));
        assert_eq!(arena.retired_slots(), 1);
        let next = arena.insert(2);
        assert_ne!(next.index(), 0, "a retired slot is never reused");
        assert_eq!(arena.get(first), None);
        assert_eq!(arena.get(last), None);
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn len_and_iteration_track_live_values() {
        let mut arena: Arena<u32> = Arena::new();
        let ids: Vec<_> = (0..5).map(|v| arena.insert(v)).collect();
        arena.remove(ids[1]);
        arena.remove(ids[3]);
        assert_eq!(arena.len(), 3);
        let values: Vec<_> = arena.iter().map(|(_, v)| *v).collect();
        assert_eq!(values, [0, 2, 4]);
        assert!(arena.iter().all(|(id, v)| arena.get(id) == Some(v)));
    }

    #[test]
    fn ids_print_index_and_generation() {
        let mut arena: Arena<(), NodeId> = Arena::new();
        let a = arena.insert(());
        arena.remove(a);
        let b = arena.insert(());
        assert_eq!(b.to_string(), "n0v1");
        assert_eq!("n0v1".parse::<NodeId>(), Ok(b));
        assert_ne!(
            "n0v0".parse::<NodeId>(),
            Ok(b),
            "the old generation is a different ID"
        );
        for bad in [
            "",
            "n",
            "0v1",
            "n0",
            "nv1",
            "n0v",
            "n-1v0",
            "n0v1x",
            "n+1v0",
            "n99999999999v0",
        ] {
            assert!(bad.parse::<NodeId>().is_err(), "{bad:?} parsed");
        }
    }
}

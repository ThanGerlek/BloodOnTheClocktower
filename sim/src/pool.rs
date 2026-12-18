//! Append-only, content-addressed intern table for roster bitsets.
//!
//! Cell bitsets and predicate bitsets use the same pool as messages. A published
//! [`crate::SetId`] keeps the bits it had at publication. The pool is not frozen
//! inside [`crate::StaticGame`], because claims are interned during play.

use std::collections::HashMap;

use crate::bitset::BitSet;
use crate::ids::SetId;

/// Map from bitset contents to stable ids for one play.
#[derive(Clone, Debug, Default)]
pub struct SetPool {
    sets: Vec<BitSet>,
    index: HashMap<BitSet, SetId>,
}

impl SetPool {
    /// Empty pool. The first interned set receives [`SetId`]`(0)`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the id of `set`, appending it if this pool has not seen those bits.
    ///
    /// Equal bitsets, including equal width, return the same id. The pool only
    /// grows. Insertion order assigns new ids.
    pub fn intern(&mut self, set: BitSet) -> SetId {
        if let Some(&id) = self.index.get(&set) {
            return id;
        }
        let id = SetId(u32::try_from(self.sets.len()).expect("set pool exceeded u32::MAX entries"));
        self.index.insert(set.clone(), id);
        self.sets.push(set);
        id
    }

    /// Bitset previously returned by [`Self::intern`].
    ///
    /// Panics if `id` was not issued by this pool.
    pub fn get(&self, id: SetId) -> &BitSet {
        self.sets
            .get(id.0 as usize)
            .unwrap_or_else(|| panic!("set id {} was not issued by this pool", id.0))
    }

    /// Number of distinct sets interned.
    pub fn len(&self) -> usize {
        self.sets.len()
    }

    /// Whether [`Self::intern`] has never been called.
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// Sets in [`SetId`] order. Index `id.0` is the bitset [`Self::get`] returns.
    pub fn sets(&self) -> &[BitSet] {
        &self.sets
    }
}

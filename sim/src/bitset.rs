//! Packed subsets of the universal roster set.
//!
//! Bit `k` is set when roster `k` is a member. Bits at and above `roster_count`
//! in the last word stay clear, so [`Eq`] and [`Hash`] match mathematical equality
//! and [`crate::SetPool`] can intern by bits.

use crate::ids::RosterId;

/// Packed bitset of length `roster_count`.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct BitSet {
    words: Vec<u64>,
    roster_count: usize,
}

impl BitSet {
    /// Bitset of the given width with `ids` set.
    ///
    /// Duplicate ids are a single bit. Panics if any id is `>= roster_count`.
    /// Bits at and above `roster_count` are left clear.
    pub fn from_ids(roster_count: usize, ids: impl IntoIterator<Item = RosterId>) -> Self {
        let words_len = roster_count.div_ceil(64);
        let mut words = vec![0u64; words_len];
        for id in ids {
            let index = id.0 as usize;
            assert!(
                index < roster_count,
                "roster id {index} is outside 0..{roster_count}"
            );
            words[index / 64] |= 1u64 << (index % 64);
        }
        BitSet {
            words,
            roster_count,
        }
    }

    /// Number of roster bits this set is relative to.
    pub fn roster_count(&self) -> usize {
        self.roster_count
    }

    /// Whether roster `roster` is a member.
    ///
    /// Returns `false` when `roster` is outside `0..roster_count`.
    pub fn contains(&self, roster: RosterId) -> bool {
        let index = roster.0 as usize;
        if index >= self.roster_count {
            return false;
        }
        self.words[index / 64] & (1u64 << (index % 64)) != 0
    }

    /// Members in ascending [`RosterId`] order.
    pub fn iter(&self) -> impl Iterator<Item = RosterId> + '_ {
        let roster_count = self.roster_count;
        self.words
            .iter()
            .enumerate()
            .flat_map(move |(word_index, &word)| {
                (0..64).filter_map(move |bit| {
                    if word & (1u64 << bit) == 0 {
                        return None;
                    }
                    let index = word_index * 64 + bit;
                    if index < roster_count {
                        Some(RosterId(index as u32))
                    } else {
                        None
                    }
                })
            })
    }

    /// Intersection. The result has the same width as `self`.
    ///
    /// Panics if `other.roster_count()` differs. High bits stay clear.
    pub fn and(&self, other: &BitSet) -> BitSet {
        self.require_same_width(other);
        BitSet {
            words: self
                .words
                .iter()
                .zip(other.words.iter())
                .map(|(left, right)| left & right)
                .collect(),
            roster_count: self.roster_count,
        }
    }

    /// Union. The result has the same width as `self`.
    ///
    /// Panics if `other.roster_count()` differs. High bits stay clear.
    pub fn or(&self, other: &BitSet) -> BitSet {
        self.require_same_width(other);
        BitSet {
            words: self
                .words
                .iter()
                .zip(other.words.iter())
                .map(|(left, right)| left | right)
                .collect(),
            roster_count: self.roster_count,
        }
    }

    /// Complement relative to this set's roster width.
    ///
    /// High bits above `roster_count` stay clear.
    pub fn complement(&self) -> BitSet {
        let mut words: Vec<u64> = self.words.iter().map(|word| !word).collect();
        let leftover = self.roster_count % 64;
        if leftover != 0 {
            if let Some(last) = words.last_mut() {
                *last &= (1u64 << leftover) - 1;
            }
        }
        BitSet {
            words,
            roster_count: self.roster_count,
        }
    }

    /// Whether every member of `self` is a member of `other`.
    ///
    /// Panics if the widths differ.
    pub fn is_subset(&self, other: &BitSet) -> bool {
        self.require_same_width(other);
        self.words
            .iter()
            .zip(other.words.iter())
            .all(|(left, right)| left & !right == 0)
    }

    /// Whether the two sets share a member.
    ///
    /// Panics if the widths differ.
    pub fn intersects(&self, other: &BitSet) -> bool {
        self.require_same_width(other);
        self.words
            .iter()
            .zip(other.words.iter())
            .any(|(left, right)| left & right != 0)
    }

    /// Number of members.
    pub fn count(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    fn require_same_width(&self, other: &BitSet) {
        assert_eq!(
            self.roster_count, other.roster_count,
            "bitset widths differ: {} and {}",
            self.roster_count, other.roster_count
        );
    }
}

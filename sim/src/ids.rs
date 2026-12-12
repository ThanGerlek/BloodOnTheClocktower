//! Seat, character, roster, cell, and set identifiers, plus the living/vote mask.
//!
//! [`PlayerId`]` (0)` is seat P1 in the notes. Masks are `u64`, so a game has at most 64 players.

/// Index of a player. `PlayerId(0)` is the note's P1.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct PlayerId(pub u16);

/// Index of a character in [`crate::StaticGame::characters`].
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct CharacterId(pub u16);

/// Index of a roster in [`crate::StaticGame::rosters`].
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct RosterId(pub u32);

/// Index of a bitset in a [`crate::SetPool`]. Equal sets share one id.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct SetId(pub u32);

/// Index of a cell in one player's partition.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub struct CellId(pub u32);

/// Subset of players, bit `player` set when that seat is a member.
///
/// Used for approval ballots and the living set. Only bits `0..64` are
/// representable. [`PlayerMask::full`] builds the mask of players `0..n`.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default)]
pub struct PlayerMask(pub u64);

impl PlayerMask {
    /// Mask with bits `0..n` set.
    ///
    /// Panics if `n > 64`.
    pub fn full(n: usize) -> Self {
        assert!(n <= 64, "player mask holds at most 64 players, got {n}");
        if n == 64 {
            PlayerMask(u64::MAX)
        } else {
            PlayerMask((1u64 << n) - 1)
        }
    }

    /// Whether `player`'s bit is set.
    ///
    /// Panics if `player` does not fit in the mask (`player.0 >= 64`).
    pub fn contains(self, player: PlayerId) -> bool {
        let bit = bit(player);
        self.0 & bit != 0
    }

    /// Set `player`'s bit.
    ///
    /// Panics if `player` does not fit in the mask (`player.0 >= 64`).
    pub fn insert(&mut self, player: PlayerId) {
        self.0 |= bit(player);
    }

    /// Clear `player`'s bit. Clearing an absent bit leaves the mask unchanged.
    ///
    /// Panics if `player` does not fit in the mask (`player.0 >= 64`).
    pub fn remove(&mut self, player: PlayerId) {
        self.0 &= !bit(player);
    }

    /// Number of set bits.
    pub fn count(self) -> usize {
        self.0.count_ones() as usize
    }
}

fn bit(player: PlayerId) -> u64 {
    assert!(
        player.0 < 64,
        "player id {} does not fit in a mask",
        player.0
    );
    1u64 << player.0
}

//! Private observations and the information partition they induce.
//!
//! A message does not change [`CellPartition::members`]. Weight updates live in
//! [`crate::CellTable`].

use crate::bitset::BitSet;
use crate::game::StaticGame;
use crate::ids::{CellId, CharacterId, PlayerId, RosterId};

/// The signal dealt to one seat from one roster.
///
/// A Good seat has [`Self::demon_player`]` = None` even when the character and the
/// predicate bit already determine the demon. Inference belongs to the cell.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub struct Observation {
    /// Character on this seat.
    pub character: CharacterId,
    /// Whether that character's predicate contains this roster.
    pub predicate_holds: bool,
    /// Demon seat when this seat is Evil. `None` when this seat is Good.
    pub demon_player: Option<PlayerId>,
}

/// One player's partition of the roster table, for every player.
///
/// `cell_id[player][roster]` is the cell. `members[player][cell]` is the rosters
/// in it. `cell_obs[player][cell]` is the observation those rosters share.
///
/// Invariants a [`partition`] result must meet, and that a hand-built value used
/// with the query functions is assumed to meet:
///
/// - `cell_id[player].len()` is `R` for every player.
/// - `cell_obs[player][cell_id[player][k]]` equals the observation of player
///   `player` at roster `k`.
/// - `members[player][c]` is exactly the rosters whose cell id is `c`, and those
///   bitsets partition the roster table.
/// - Two cells of the same player have different observations.
#[derive(Clone, Eq, PartialEq, Debug)]
pub struct CellPartition {
    /// `cell_id[player][roster]`.
    pub cell_id: Vec<Vec<CellId>>,
    /// `members[player][cell]`.
    pub members: Vec<Vec<BitSet>>,
    /// `cell_obs[player][cell]`.
    pub cell_obs: Vec<Vec<Observation>>,
}

/// Observation of `player` in `roster`.
///
/// `character` is `char_of[roster][player]`. `predicate_holds` is bit `roster` of
/// that character's predicate. `demon_player` is `demon_of[roster]` when
/// `align_of[roster][player]` is Evil, and `None` when the seat is Good.
#[allow(unused_variables)]
pub fn observation_at(game: &StaticGame, player: PlayerId, roster: RosterId) -> Observation {
    todo!("cells::observation_at")
}

/// Partition each player's rosters by [`observation_at`].
///
/// Cell ids are a dense labeling per player. Their numeric values are not part of
/// the contract across row reorderings. `members`, `cell_obs`, and `cell_id` agree
/// with each other. This function does not intern sets and does not shrink cells.
#[allow(unused_variables)]
pub fn partition(game: &StaticGame) -> CellPartition {
    todo!("cells::partition")
}

//! Hard knowledge. `K` reads cells and does not read weights.
//!
//! [`crate::certain`] is the other operator. A stack names each one. Nothing in
//! these types rewrites `K` into `C`.

use crate::belief::CellTable;
use crate::bitset::BitSet;
use crate::cells::CellPartition;
use crate::ids::{PlayerId, RosterId};

/// Whether player `player` knows `phi` at `roster`.
///
/// True when that player's cell at `roster` is a subset of `phi`. Does not read a
/// [`CellTable`]. A message, true or false, does not change the cell this tests.
#[allow(unused_variables)]
pub fn knows(cells: &CellPartition, player: PlayerId, roster: RosterId, phi: &BitSet) -> bool {
    todo!("knowledge::knows")
}

/// Rosters at which [`knows`] holds.
///
/// The result has the same width as `phi`. Bit `k` is set when
/// `cell(player, k)` is a subset of `phi`.
#[allow(unused_variables)]
pub fn knows_extension(cells: &CellPartition, player: PlayerId, phi: &BitSet) -> BitSet {
    todo!("knowledge::knows_extension")
}

/// A proposition built from roster-sets with `K`, `C`, and boolean connectives.
///
/// [`Epistemic::Knows`] does not read weights. [`Epistemic::Certain`] does not
/// treat a zero-weight roster as still possible. Mixed stacks are ordinary values.
#[derive(Clone, Debug)]
pub enum Epistemic {
    /// A fixed set of rosters.
    Prop(BitSet),
    /// `K_player` applied to the inner proposition.
    Knows(PlayerId, Box<Epistemic>),
    /// `C_player` applied to the inner proposition.
    Certain(PlayerId, Box<Epistemic>),
    /// Conjunction.
    And(Vec<Epistemic>),
    /// Disjunction.
    Or(Vec<Epistemic>),
    /// Negation relative to the roster table.
    Not(Box<Epistemic>),
}

/// Extension of `query`: the rosters at which it holds.
///
/// [`Epistemic::Knows`] is [`knows_extension`] and does not read `table`.
/// [`Epistemic::Certain`] is [`crate::certain_extension`] and is recomputed from
/// `table`. [`Epistemic::Prop`] is that bitset. Boolean nodes are bitwise and, or,
/// and complement relative to the roster width. The result has that width, with
/// high bits clear.
#[allow(unused_variables)]
pub fn extension(query: &Epistemic, cells: &CellPartition, table: &CellTable) -> BitSet {
    todo!("knowledge::extension")
}

/// Whether `query` holds at `roster`.
///
/// Equivalent to bit `roster` of [`extension`]. `Knows` does not read `table`.
/// `Certain` does not read cell membership except to find which row the roster
/// sits on.
#[allow(unused_variables)]
pub fn holds_at(
    query: &Epistemic,
    cells: &CellPartition,
    table: &CellTable,
    roster: RosterId,
) -> bool {
    todo!("knowledge::holds_at")
}

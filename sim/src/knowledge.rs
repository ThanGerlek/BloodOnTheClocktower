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
pub fn knows(cells: &CellPartition, player: PlayerId, roster: RosterId, phi: &BitSet) -> bool {
    let cell = cells.cell_id[player.0 as usize][roster.0 as usize];
    let members = &cells.members[player.0 as usize][cell.0 as usize];
    members.is_subset(phi)
}

/// Rosters at which [`knows`] holds.
///
/// The result has the same width as `phi`. Bit `k` is set when
/// `cell(player, k)` is a subset of `phi`.
pub fn knows_extension(cells: &CellPartition, player: PlayerId, phi: &BitSet) -> BitSet {
    let width = phi.roster_count();
    let known = (0..width).filter_map(|index| {
        let roster = RosterId(index as u32);
        knows(cells, player, roster, phi).then_some(roster)
    });
    BitSet::from_ids(width, known)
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
pub fn extension(query: &Epistemic, cells: &CellPartition, table: &CellTable) -> BitSet {
    match query {
        Epistemic::Prop(phi) => phi.clone(),
        Epistemic::Knows(player, inner) => {
            let phi = extension(inner, cells, table);
            knows_extension(cells, *player, &phi)
        }
        Epistemic::Certain(player, inner) => {
            let phi = extension(inner, cells, table);
            crate::belief::certain_extension(table, cells, *player, &phi)
        }
        Epistemic::And(parts) => match parts.split_first() {
            Some((head, tail)) => tail
                .iter()
                .fold(extension(head, cells, table), |acc, part| {
                    acc.and(&extension(part, cells, table))
                }),
            None => every_roster(roster_width(cells)),
        },
        Epistemic::Or(parts) => match parts.split_first() {
            Some((head, tail)) => tail
                .iter()
                .fold(extension(head, cells, table), |acc, part| {
                    acc.or(&extension(part, cells, table))
                }),
            None => no_rosters(roster_width(cells)),
        },
        Epistemic::Not(inner) => extension(inner, cells, table).complement(),
    }
}

/// Whether `query` holds at `roster`.
///
/// Equivalent to bit `roster` of [`extension`]. `Knows` does not read `table`.
/// `Certain` does not read cell membership except to find which row the roster
/// sits on.
pub fn holds_at(
    query: &Epistemic,
    cells: &CellPartition,
    table: &CellTable,
    roster: RosterId,
) -> bool {
    extension(query, cells, table).contains(roster)
}

fn roster_width(cells: &CellPartition) -> usize {
    cells.cell_id.first().map_or(0, Vec::len)
}

fn every_roster(roster_count: usize) -> BitSet {
    BitSet::from_ids(
        roster_count,
        (0..roster_count).map(|index| RosterId(index as u32)),
    )
}

fn no_rosters(roster_count: usize) -> BitSet {
    BitSet::from_ids(roster_count, std::iter::empty())
}

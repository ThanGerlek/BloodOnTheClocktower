//! Claim language. Compilation produces a [`crate::SetId`]. The transcript stores that id.
//!
//! Two formulas with the same bits are one id, including a `K` claim and a `C`
//! claim whose extensions coincide. The operators stay different queries until
//! this function compiles one of them. A later table change does not rewrite an
//! id already stored. The engine still accepts a [`crate::SetId`] that did not
//! come from this language.

use crate::game::Alignment;
use crate::ids::{CharacterId, PlayerId, SetId};
use crate::policy::QueryCtx;
use crate::pool::SetPool;

/// A generator clause. The object that enters a transcript is the compiled set.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum Claim {
    /// Seat `player` holds `character`.
    SeatIs(PlayerId, CharacterId),
    /// Seat `player` has this alignment.
    SeatAlign(PlayerId, Alignment),
    /// Seat `player` is the demon.
    SeatIsDemon(PlayerId),
    /// Character `character`'s predicate holds.
    PredicateHolds(CharacterId),
    /// The queried cell's member set. Uses [`QueryCtx::me`] and [`QueryCtx::cell`],
    /// which on a counterfactual row are that row's seat and cell.
    OwnCell,
    /// `K_player` of the inner claim, compiled from cells, not from weights.
    Knows(PlayerId, Box<Claim>),
    /// `C_player` of the inner claim, compiled from `ctx.table`.
    Certain(PlayerId, Box<Claim>),
    /// Conjunction.
    And(Vec<Claim>),
    /// Disjunction.
    Or(Vec<Claim>),
    /// Complement relative to the roster table.
    Not(Box<Claim>),
}

/// Compile `claim` against `ctx` and intern the bits.
///
/// [`Claim::Certain`] reads the current table. [`Claim::Knows`] does not. [`Claim::OwnCell`]
/// reads the queried cell. [`Claim::Not`] is complement relative to the roster
/// width, with high bits clear. The returned id is the intern of those bits. A
/// later change to the table does not change it.
#[allow(unused_variables)]
pub fn compile(claim: &Claim, ctx: &QueryCtx, pool: &mut SetPool) -> SetId {
    todo!("claims::compile")
}

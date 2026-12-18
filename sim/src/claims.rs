//! Claim language. Compilation produces a [`crate::SetId`]. The transcript stores that id.
//!
//! Two formulas with the same bits are one id, including a `K` claim and a `C`
//! claim whose extensions coincide. The operators stay different queries until
//! this function compiles one of them. A later table change does not rewrite an
//! id already stored. The engine still accepts a [`crate::SetId`] that did not
//! come from this language.

use crate::belief::certain_extension;
use crate::bitset::BitSet;
use crate::game::Alignment;
use crate::ids::{CharacterId, PlayerId, RosterId, SetId};
use crate::knowledge::knows_extension;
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
pub fn compile(claim: &Claim, ctx: &QueryCtx, pool: &mut SetPool) -> SetId {
    pool.intern(claim_bits(claim, ctx))
}

fn claim_bits(claim: &Claim, ctx: &QueryCtx) -> BitSet {
    let width = ctx.game.rosters.len();
    match claim {
        Claim::SeatIs(player, character) => {
            let seat = player.0 as usize;
            rosters_where(width, |roster| ctx.game.char_of[roster][seat] == *character)
        }
        Claim::SeatAlign(player, alignment) => {
            let seat = player.0 as usize;
            rosters_where(width, |roster| {
                let character = ctx.game.char_of[roster][seat];
                ctx.game.characters[character.0 as usize].alignment == *alignment
            })
        }
        Claim::SeatIsDemon(player) => {
            rosters_where(width, |roster| ctx.game.demon_of[roster] == *player)
        }
        Claim::PredicateHolds(character) => {
            let predicate = &ctx.game.characters[character.0 as usize].predicate;
            assert_eq!(
                predicate.roster_count(),
                width,
                "predicate width {} does not match roster count {width}",
                predicate.roster_count()
            );
            predicate.clone()
        }
        Claim::OwnCell => ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize].clone(),
        Claim::Knows(player, inner) => {
            let phi = claim_bits(inner, ctx);
            knows_extension(ctx.cells, *player, &phi)
        }
        Claim::Certain(player, inner) => {
            let phi = claim_bits(inner, ctx);
            certain_extension(ctx.table, ctx.cells, *player, &phi)
        }
        Claim::And(clauses) => clauses.iter().fold(all_rosters(width), |acc, clause| {
            acc.and(&claim_bits(clause, ctx))
        }),
        Claim::Or(clauses) => clauses.iter().fold(no_rosters(width), |acc, clause| {
            acc.or(&claim_bits(clause, ctx))
        }),
        Claim::Not(inner) => claim_bits(inner, ctx).complement(),
    }
}

fn rosters_where(width: usize, mut pred: impl FnMut(usize) -> bool) -> BitSet {
    BitSet::from_ids(
        width,
        (0..width)
            .filter(|roster| pred(*roster))
            .map(|roster| RosterId(roster as u32)),
    )
}

fn no_rosters(width: usize) -> BitSet {
    BitSet::from_ids(width, std::iter::empty())
}

fn all_rosters(width: usize) -> BitSet {
    no_rosters(width).complement()
}

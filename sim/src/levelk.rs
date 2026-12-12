//! Level-0 heuristics, level-k search, and the script that locks the phase rules.
//!
//! Tie-break is lowest [`PlayerId`] wherever the action is a seat. Talk ties use
//! the candidate order below: the first maximum wins. A random tie-break is a
//! mixed strategy and is out of this crate.
//!
//! Level `k` attributes level `k - 1`. The bottom of that chain is [`Level0`],
//! not [`LevelK`]` { level: 0 }`. The engine must snapshot with the attributed
//! policy. Snapshotting [`LevelK::talk`] would nest a search inside every cell.

use crate::ids::PlayerMask;
use crate::ids::{PlayerId, SetId};
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::transcript::TalkAction;

/// Level 0. Reads only the queried row and the public columns.
///
/// Both variants share the vote and murder rules. The talk rule is the variant.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Level0 {
    /// Always [`TalkAction::Silence`].
    Silent,
    /// Intern and say the member set of the queried cell, once.
    ///
    /// The cell is [`QueryCtx::cell`] of [`QueryCtx::me`], including when that
    /// row is counterfactual. If that set is already banned for `me`, stay silent.
    BroadcastCell,
}

/// Level-k search for `level >= 1`.
///
/// Attributes a policy of level `level - 1`, which is [`Level0::BroadcastCell`]
/// when `level == 1` for talk only in the sense that the *bottom* of attribution
/// is the level-0 family the caller is modeling. This type does not pick the
/// level-0 talk variant. The engine passes the attributed [`Policy`] into the
/// belief updates. [`LevelK::talk`] builds hypotheticals by calling that lower
/// policy, not by calling itself at the same level.
///
/// Panics if `level == 0`. Callers use [`Level0`] there.
///
/// # Talk candidates
///
/// The search set is this list plus silence, minus banned ids. It is not the
/// power set. Nested `K`/`C` stacks are not enumerated. They remain available on
/// [`crate::Epistemic`].
///
/// Atoms, which the later clauses refer back to, in this order:
///
/// 1. `SeatIs(player, character)` for ascending players, and for each player
///    ascending characters.
/// 2. `SeatAlign(player, Good)` then `SeatAlign(player, Evil)`, ascending players.
/// 3. `SeatIsDemon(player)`, ascending players.
/// 4. `PredicateHolds(character)`, ascending characters.
/// 5. `OwnCell`.
///
/// Candidates, first maximum wins:
///
/// 1. Silence.
/// 2. Each atom, in the atom order.
/// 3. `Not` of each atom, in the atom order.
/// 4. `And` of two atoms-or-negations. Pairs are lexicographic by atom index, the
///    earlier index first, with no swapped duplicate. Negations are ordered after
///    the bare atoms they negate, bare atom before its negation.
/// 5. `Or` of two atoms-or-negations, same pairing, after every `And`.
/// 6. `Knows(player, atom)` for ascending players, each atom in atom order.
/// 7. `Certain(player, atom)`, same scheme, after every `Knows`.
///
/// Drop a `Say` whose compiled id is banned for the acting player. Two claims
/// that compile to the same id are one candidate. Keep the earliest.
///
/// # Expected utility
///
/// Hold the acting player's candidate fixed. At each roster `k` with positive
/// weight in the acting cell, other seats play the snapshotted action of their
/// cell under the attributed policy. The next statement is silence with
/// probability 1 when nobody speaks, and otherwise uniform over the speakers.
/// Each possible next statement produces a table. Score it by the terminal payoff
/// on the hypothesized rows: ballots from each seat after the hypothesized tail
/// update, the execution those ballots produce, and, when that row's demon is
/// still alive, the murder read from the demon's row among players alive after
/// that hypothesized execution. The payoff uses `align_of[k]` and that
/// hypothesis's living set. Average over `k` by the acting cell's weights.
///
/// The hypothetical uses [`crate::occupied_cells_stay_silent`] under the
/// attributed policies and the same `stage_cap` as the true play.
///
/// Vote candidates are every mask with bits only in `0..N`, including empty.
/// On a tie, the smallest mask as a `u64` wins. Murder candidates are every
/// player in the post-execution living set, including the demon. On a tie, the
/// lowest [`PlayerId`] wins. Suicide is legal for this search. It is not
/// [`Level0`]'s murder rule.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct LevelK {
    /// Search depth. Must be at least 1.
    pub level: u32,
}

/// Submit one set until it is published, then stay silent.
///
/// Ignores the table. After the broadcast, saying the set again is illegal, so
/// the script goes silent instead. "Always name a fixed set" is not a legal
/// policy past that broadcast.
///
/// Vote is the empty mask. Murder is the lowest [`PlayerId`] in
/// [`crate::MurderCtx::alive`]. Both are legal pure actions. The script exists
/// to lock deliberation, not to choose a lynch.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct SubmitUntilPublished {
    /// Set to resubmit until this player broadcasts it.
    pub message: SetId,
}

impl Policy for Level0 {
    #[allow(unused_variables)]
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        todo!("levelk::Level0::talk")
    }

    #[allow(unused_variables)]
    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        todo!("levelk::Level0::vote")
    }

    #[allow(unused_variables)]
    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        todo!("levelk::Level0::murder")
    }
}

impl Policy for LevelK {
    #[allow(unused_variables)]
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        todo!("levelk::LevelK::talk")
    }

    #[allow(unused_variables)]
    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        todo!("levelk::LevelK::vote")
    }

    #[allow(unused_variables)]
    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        todo!("levelk::LevelK::murder")
    }
}

impl Policy for SubmitUntilPublished {
    #[allow(unused_variables)]
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        todo!("levelk::SubmitUntilPublished::talk")
    }

    #[allow(unused_variables)]
    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        todo!("levelk::SubmitUntilPublished::vote")
    }

    #[allow(unused_variables)]
    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        todo!("levelk::SubmitUntilPublished::murder")
    }
}

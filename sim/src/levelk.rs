//! Level-0 heuristics, level-k search, and the script that locks the phase rules.
//!
//! Tie-break is lowest [`PlayerId`] wherever the action is a seat. Talk ties use
//! the candidate order below: the first maximum wins. A random tie-break is a
//! mixed strategy and is out of this crate.
//!
//! Level `k` attributes level `k - 1`. The bottom of that chain is [`Level0`],
//! not [`LevelK`]` { level: 0 }`. The engine must snapshot with the attributed
//! policy. Snapshotting [`LevelK::talk`] would nest a search inside every cell.

use crate::belief::credence;
use crate::bitset::BitSet;
use crate::game::{Alignment, StaticGame};
use crate::ids::PlayerMask;
use crate::ids::{PlayerId, RosterId, SetId};
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::transcript::{is_banned, TalkAction};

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
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        match self {
            Level0::Silent => TalkAction::Silence,
            Level0::BroadcastCell => broadcast_cell(ctx, pool),
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        demon_argmax_vote(ctx)
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        good_argmax_murder(ctx)
    }
}

pub(crate) fn broadcast_cell(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    let members = ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize].clone();
    let id = pool.intern(members);
    if is_banned(&ctx.view.prefix, ctx.me, id) {
        TalkAction::Silence
    } else {
        TalkAction::Say(id)
    }
}

pub(crate) fn demon_argmax_vote(ctx: &QueryCtx) -> PlayerMask {
    let n = player_count(ctx.game);
    let mut best: Option<(OrderedF64, usize)> = None;
    for seat in 0..n {
        let score = demon_credence(ctx, PlayerId(seat as u16));
        match best {
            Some((best_score, _)) if score > best_score => best = Some((score, seat)),
            None => best = Some((score, seat)),
            _ => {}
        }
    }
    let Some((_, seat)) = best else {
        return PlayerMask(0);
    };
    let mut mask = PlayerMask(0);
    mask.insert(PlayerId(seat as u16));
    mask
}

pub(crate) fn good_argmax_murder(ctx: &MurderCtx) -> PlayerId {
    let me = ctx.query.me.0 as usize;
    let cell = ctx.query.cell.0 as usize;
    let lowest = lowest_living(ctx.alive);
    let Some(demon) = ctx.query.cells.cell_obs[me][cell].demon_player else {
        return lowest;
    };
    let n = player_count(ctx.query.game);
    let mut best: Option<(OrderedF64, PlayerId)> = None;
    for seat in 0..n {
        let player = PlayerId(seat as u16);
        if !ctx.alive.contains(player) || player == demon {
            continue;
        }
        let score = good_credence(&ctx.query, player);
        match best {
            Some((best_score, _)) if score > best_score => best = Some((score, player)),
            None => best = Some((score, player)),
            _ => {}
        }
    }
    best.map(|(_, player)| player).unwrap_or(lowest)
}

fn demon_credence(ctx: &QueryCtx, seat: PlayerId) -> OrderedF64 {
    let phi = rosters_where(ctx.game, |roster| ctx.game.demon_of[roster] == seat);
    OrderedF64(credence(ctx.table, ctx.cells, ctx.me, ctx.cell, &phi))
}

fn good_credence(ctx: &QueryCtx, seat: PlayerId) -> OrderedF64 {
    let phi = rosters_where(ctx.game, |roster| {
        ctx.game
            .align_of
            .get(roster)
            .and_then(|row| row.get(seat.0 as usize))
            .is_some_and(|align| *align == Alignment::Good)
    });
    OrderedF64(credence(ctx.table, ctx.cells, ctx.me, ctx.cell, &phi))
}

/// Total order on finite scores. NaN sorts below every finite value.
#[derive(Copy, Clone, PartialEq)]
struct OrderedF64(f64);

impl PartialOrd for OrderedF64 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Eq for OrderedF64 {}

impl Ord for OrderedF64 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

fn rosters_where(game: &StaticGame, mut pred: impl FnMut(usize) -> bool) -> BitSet {
    let roster_count = game.demon_of.len();
    let ids = (0..roster_count)
        .filter(|roster| pred(*roster))
        .map(|roster| RosterId(roster as u32));
    BitSet::from_ids(roster_count, ids)
}

pub(crate) fn player_count(game: &StaticGame) -> usize {
    game.rosters
        .first()
        .map(|roster| roster.0.len())
        .or_else(|| game.align_of.first().map(Vec::len))
        .unwrap_or(0)
}

fn lowest_living(alive: PlayerMask) -> PlayerId {
    let bit = alive.0.trailing_zeros();
    if bit >= 64 {
        PlayerId(0)
    } else {
        PlayerId(bit as u16)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::belief::CellTable;
    use crate::cells::{CellPartition, Observation};
    use crate::game::{Character, Roster};
    use crate::ids::{CellId, CharacterId};
    use crate::transcript::{Statement, Transcript, WorkingView};

    fn character(name: &str, alignment: Alignment, demon: bool) -> Character {
        Character {
            name: name.to_string(),
            alignment,
            demon,
            predicate: BitSet::from_ids(6, Vec::<RosterId>::new()),
        }
    }

    fn obs(demon: Option<PlayerId>) -> Observation {
        Observation {
            character: CharacterId(0),
            predicate_holds: false,
            demon_player: demon,
        }
    }

    /// Six-roster example from Representation.md. `PlayerId(0)` is P1.
    fn six() -> (StaticGame, CellPartition, CellTable) {
        let seats = [
            [0u16, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        let demons = [0u16, 0, 1, 2, 1, 2];
        let rosters = seats
            .iter()
            .map(|row| Roster(row.iter().copied().map(CharacterId).collect()))
            .collect();
        let align_of = seats
            .iter()
            .map(|row| {
                row.iter()
                    .map(|id| {
                        if *id == 0 {
                            Alignment::Evil
                        } else {
                            Alignment::Good
                        }
                    })
                    .collect()
            })
            .collect();
        let game = StaticGame {
            characters: vec![
                character("D", Alignment::Evil, true),
                character("X", Alignment::Good, false),
                character("Y", Alignment::Good, false),
            ],
            rosters,
            char_of: seats
                .iter()
                .map(|row| row.iter().copied().map(CharacterId).collect())
                .collect(),
            align_of,
            demon_of: demons.iter().copied().map(PlayerId).collect(),
            good_count: vec![2; 6],
            evil_count: vec![1; 6],
        };
        let cell_id = vec![
            vec![0u32, 0, 1, 1, 2, 2],
            vec![0, 1, 2, 3, 2, 0],
            vec![0, 1, 2, 3, 1, 3],
        ];
        let member_lists = [
            vec![vec![0u32, 1], vec![2, 3], vec![4, 5]],
            vec![vec![0, 5], vec![1], vec![2, 4], vec![3]],
            vec![vec![0], vec![1, 4], vec![2], vec![3, 5]],
        ];
        let members = member_lists
            .iter()
            .map(|cells| {
                cells
                    .iter()
                    .map(|ids| BitSet::from_ids(6, ids.iter().copied().map(RosterId)))
                    .collect()
            })
            .collect();
        let cell_obs = vec![
            vec![obs(Some(PlayerId(0))), obs(None), obs(None)],
            vec![obs(None), obs(None), obs(Some(PlayerId(1))), obs(None)],
            vec![obs(None), obs(None), obs(None), obs(Some(PlayerId(2)))],
        ];
        let cells = CellPartition {
            cell_id: cell_id
                .into_iter()
                .map(|row| row.into_iter().map(CellId).collect())
                .collect(),
            members,
            cell_obs,
        };
        let mut weights = vec![vec![0.0; 6]; 3];
        for (player, cells_of) in member_lists.iter().enumerate() {
            for ids in cells_of {
                let share = 1.0 / ids.len() as f64;
                for id in ids {
                    weights[player][*id as usize] = share;
                }
            }
        }
        let table = CellTable::from_weights(&weights);
        (game, cells, table)
    }

    fn ctx<'a>(
        game: &'a StaticGame,
        cells: &'a CellPartition,
        table: &'a CellTable,
        view: &'a WorkingView,
        me: PlayerId,
        cell: u32,
    ) -> QueryCtx<'a> {
        QueryCtx {
            game,
            cells,
            table,
            view,
            me,
            cell: CellId(cell),
        }
    }

    #[test]
    fn level0_on_the_six_roster_cells() {
        let (game, cells, table) = six();
        let view = WorkingView::default();
        let mut pool = SetPool::new();

        let p2 = ctx(&game, &cells, &table, &view, PlayerId(1), 3);
        assert_eq!(Level0::BroadcastCell.vote(&p2), {
            let mut mask = PlayerMask(0);
            mask.insert(PlayerId(2));
            mask
        });

        let p1 = ctx(&game, &cells, &table, &view, PlayerId(0), 1);
        assert_eq!(Level0::Silent.vote(&p1), {
            let mut mask = PlayerMask(0);
            mask.insert(PlayerId(1));
            mask
        });

        let demon = ctx(&game, &cells, &table, &view, PlayerId(2), 3);
        assert_eq!(Level0::BroadcastCell.vote(&demon), {
            let mut mask = PlayerMask(0);
            mask.insert(PlayerId(2));
            mask
        });

        let said = Level0::BroadcastCell.talk(&p2, &mut pool);
        let TalkAction::Say(id) = said else {
            panic!("P2 announces the cell, got {said:?}");
        };
        assert_eq!(pool.get(id), &BitSet::from_ids(6, [RosterId(3)]));
        let banned = WorkingView {
            prefix: Transcript(vec![Statement::Said {
                player: PlayerId(1),
                message: id,
            }]),
            silent_run: 0,
            tail_established: false,
        };
        let p2_banned = ctx(&game, &cells, &table, &banned, PlayerId(1), 3);
        assert_eq!(
            Level0::BroadcastCell.talk(&p2_banned, &mut pool),
            TalkAction::Silence
        );
        assert_eq!(Level0::Silent.talk(&p2, &mut pool), TalkAction::Silence);
        assert_eq!(pool.len(), 1);

        let murder = Level0::Silent.murder(&MurderCtx {
            query: demon,
            executed: None,
            alive: PlayerMask::full(3),
        });
        assert_eq!(murder, PlayerId(0));
    }

    #[test]
    fn good_cell_murder_is_the_lowest_living_seat() {
        let game = StaticGame {
            characters: vec![character("X", Alignment::Good, false)],
            rosters: vec![Roster(vec![CharacterId(0); 3])],
            char_of: vec![vec![CharacterId(0); 3]],
            align_of: vec![vec![Alignment::Evil, Alignment::Evil, Alignment::Good]],
            demon_of: vec![PlayerId(2)],
            good_count: vec![1],
            evil_count: vec![2],
        };
        let cells = CellPartition {
            cell_id: vec![vec![CellId(0)]; 3],
            members: vec![vec![BitSet::from_ids(1, [RosterId(0)])]; 3],
            cell_obs: vec![vec![obs(None)]; 3],
        };
        let table = CellTable::from_weights(&[vec![1.0], vec![1.0], vec![1.0]]);
        let view = WorkingView::default();
        let query = ctx(&game, &cells, &table, &view, PlayerId(0), 0);
        let murder = Level0::Silent.murder(&MurderCtx {
            query,
            executed: None,
            alive: PlayerMask::full(3),
        });
        assert_eq!(murder, PlayerId(0));
    }
}

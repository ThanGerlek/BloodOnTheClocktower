//! Pure policies that sit beside [`crate::Level0`].
//!
//! [`Cover`] and [`Reply`] choose a message from the queried cell and the prefix.
//! [`DemonSupport`] approves every seat that is still a live demon hypothesis.
//! [`Respond`] scores every approval mask against the ballots those rules would
//! cast on the other seats. None of them searches talk, and none of them calls
//! [`crate::LevelK`].

use crate::bitset::BitSet;
use crate::game::Alignment;
use crate::ids::{PlayerId, PlayerMask, RosterId};
use crate::levelk::{broadcast_cell, demon_argmax_vote, good_argmax_murder, player_count, Level0};
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::{execution_result, terminal_score};
use crate::transcript::{is_banned, Statement, TalkAction};

/// Evil seats name one shared frame. Good seats announce their cell.
///
/// The frame is the lowest [`PlayerId`] other than the demon pointer on the
/// queried cell. Both Evil seats can compute it from that pointer. The message
/// is the set of rosters in which that frame seat is the demon. After that set
/// is banned, the seat stays silent. The Evil ballot is the singleton frame.
/// A Good cell uses [`Level0::BroadcastCell`] and the level-0 vote.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct Cover;

/// Refute a broadcast the queried cell excludes, otherwise announce the cell.
///
/// The refutation is the set of rosters at which this seat's cell is disjoint
/// from the broadcast. That is `K` of the complement, built from `cell_id` and
/// `members`. The first such set that is not yet banned is the action. If every
/// refutation is banned, or the prefix offers none, the action is
/// [`Level0::BroadcastCell`].
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct Reply;

/// Approve every seat that is the demon somewhere in the positive support.
///
/// Talk is silence. This is the closed-form hedge, not a best response.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct DemonSupport;

/// Which vote rule [`Respond`] attributes to the other seats.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum VoteGuess {
    /// Other seats cast [`Level0`]'s demon-argmax singleton.
    Singleton,
    /// Other seats cast [`DemonSupport`]'s ballot.
    DemonSupport,
}

/// Announce the cell, and vote the approval mask with the best expected score.
///
/// The guess is not a field of [`QueryCtx`]. It is how this policy attributes
/// the other seats without a trait object. On each roster in the acting cell's
/// positive support, those seats cast the guessed ballot from their own cell,
/// and the acting seat casts the candidate. [`execution_result`] chooses the
/// execution. If that seat is not the roster's demon, level-0 murder runs on
/// the demon's cell. A Good acting seat maximizes the terminal score. An Evil
/// acting seat maximizes one minus that score. Ties keep the smallest mask.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct Respond {
    /// Ballots attributed to every seat other than the actor.
    pub guess: VoteGuess,
}

impl Policy for Cover {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        let Some(demon) = observation(ctx).demon_player else {
            return broadcast_cell(ctx, pool);
        };
        let frame = frame_seat(demon, player_count(ctx.game));
        let claim = rosters_where(ctx, |roster| ctx.game.demon_of[roster] == frame);
        let id = pool.intern(claim);
        if is_banned(&ctx.view.prefix, ctx.me, id) {
            TalkAction::Silence
        } else {
            TalkAction::Say(id)
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let Some(demon) = observation(ctx).demon_player else {
            return demon_argmax_vote(ctx);
        };
        singleton(frame_seat(demon, player_count(ctx.game)))
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        good_argmax_murder(ctx)
    }
}

impl Policy for Reply {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        let mine = &ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize];
        for statement in &ctx.view.prefix.0 {
            let Statement::Said { message, .. } = statement else {
                continue;
            };
            let bits = pool.get(*message);
            if !disjoint(mine, bits) {
                continue;
            }
            let refutation = knows_complement(ctx, bits);
            let id = pool.intern(refutation);
            if !is_banned(&ctx.view.prefix, ctx.me, id) {
                return TalkAction::Say(id);
            }
        }
        broadcast_cell(ctx, pool)
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        demon_argmax_vote(ctx)
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        good_argmax_murder(ctx)
    }
}

impl Policy for DemonSupport {
    fn talk(&self, _ctx: &QueryCtx, _pool: &mut SetPool) -> TalkAction {
        TalkAction::Silence
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        demon_support_mask(ctx)
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        good_argmax_murder(ctx)
    }
}

impl Policy for Respond {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        Level0::BroadcastCell.talk(ctx, pool)
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let n = player_count(ctx.game);
        let Some(limit) = 1u64.checked_shl(u32::try_from(n).unwrap_or(u32::MAX)) else {
            return PlayerMask(0);
        };
        let mut best_mask = PlayerMask(0);
        let mut best_score = expected_utility(ctx, self.guess, best_mask);
        for bits in 1..limit {
            let mask = PlayerMask(bits);
            let score = expected_utility(ctx, self.guess, mask);
            if score > best_score {
                best_score = score;
                best_mask = mask;
            }
        }
        best_mask
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        good_argmax_murder(ctx)
    }
}

fn demon_support_mask(ctx: &QueryCtx) -> PlayerMask {
    let support = ctx.table.positive_support(ctx.cells, ctx.me, ctx.cell);
    let mut mask = PlayerMask(0);
    for roster in support.iter() {
        let demon = ctx.game.demon_of[roster.0 as usize];
        if demon.0 < 64 {
            mask.insert(demon);
        }
    }
    mask
}

fn expected_utility(ctx: &QueryCtx, guess: VoteGuess, mine: PlayerMask) -> f64 {
    let n = player_count(ctx.game);
    let support = ctx.table.positive_support(ctx.cells, ctx.me, ctx.cell);
    let mut total = 0.0;
    for roster in support.iter() {
        let weight = ctx.table.weight(ctx.me, roster);
        if weight == 0.0 {
            continue;
        }
        let mut ballots = vec![PlayerMask(0); n];
        for seat in 0..n {
            if seat == ctx.me.0 as usize {
                ballots[seat] = mine;
                continue;
            }
            let mut other = *ctx;
            other.me = PlayerId(seat as u16);
            other.cell = ctx.cells.cell_id[seat][roster.0 as usize];
            ballots[seat] = match guess {
                VoteGuess::Singleton => demon_argmax_vote(&other),
                VoteGuess::DemonSupport => demon_support_mask(&other),
            };
        }
        let executed = execution_result(&ballots, n);
        let row = roster.0 as usize;
        let demon = ctx.game.demon_of[row];
        let score = if executed == Some(demon) {
            1.0
        } else {
            let mut alive = PlayerMask::full(n);
            if let Some(dead) = executed {
                if dead.0 < 64 {
                    alive.remove(dead);
                }
            }
            let mut demon_ctx = *ctx;
            demon_ctx.me = demon;
            demon_ctx.cell = ctx.cells.cell_id[demon.0 as usize][row];
            let target = Level0::Silent.murder(&MurderCtx {
                query: demon_ctx,
                executed,
                alive,
            });
            terminal_score(ctx.game, roster, executed, Some(target))
                .expect("hypothesized execution and murder are a legal outcome")
        };
        let utility = match ctx.game.align_of[row][ctx.me.0 as usize] {
            Alignment::Good => score,
            Alignment::Evil => 1.0 - score,
        };
        total += weight * utility;
    }
    total
}

fn observation<'a>(ctx: &'a QueryCtx<'a>) -> &'a crate::cells::Observation {
    &ctx.cells.cell_obs[ctx.me.0 as usize][ctx.cell.0 as usize]
}

fn frame_seat(demon: PlayerId, n: usize) -> PlayerId {
    (0..n)
        .map(|seat| PlayerId(seat as u16))
        .find(|player| *player != demon)
        .unwrap_or(demon)
}

fn singleton(player: PlayerId) -> PlayerMask {
    let mut mask = PlayerMask(0);
    if player.0 < 64 {
        mask.insert(player);
    }
    mask
}

fn rosters_where(ctx: &QueryCtx, mut pred: impl FnMut(usize) -> bool) -> BitSet {
    let roster_count = ctx.game.demon_of.len();
    let ids = (0..roster_count)
        .filter(|roster| pred(*roster))
        .map(|roster| RosterId(roster as u32));
    BitSet::from_ids(roster_count, ids)
}

fn disjoint(members: &BitSet, message: &BitSet) -> bool {
    members.iter().all(|roster| !message.contains(roster))
}

fn knows_complement(ctx: &QueryCtx, message: &BitSet) -> BitSet {
    let me = ctx.me.0 as usize;
    let cell_ids = &ctx.cells.cell_id[me];
    let mut ids = Vec::new();
    for (roster, cell) in cell_ids.iter().enumerate() {
        let members = &ctx.cells.members[me][cell.0 as usize];
        if disjoint(members, message) {
            ids.push(RosterId(roster as u32));
        }
    }
    BitSet::from_ids(cell_ids.len(), ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::belief::CellTable;
    use crate::cells::{CellPartition, Observation};
    use crate::game::{Character, Roster, StaticGame};
    use crate::ids::{CellId, CharacterId};
    use crate::transcript::{Statement, Transcript, WorkingView};

    fn assert_send_sync<T: Send + Sync>() {}

    fn obs(demon: Option<PlayerId>) -> Observation {
        Observation {
            character: CharacterId(0),
            predicate_holds: false,
            demon_player: demon,
        }
    }

    fn character() -> Character {
        Character {
            name: "X".to_string(),
            alignment: Alignment::Good,
            demon: false,
            predicate: BitSet::from_ids(0, Vec::<RosterId>::new()),
        }
    }

    fn mask(seats: &[u16]) -> PlayerMask {
        let mut mask = PlayerMask(0);
        for seat in seats {
            mask.insert(PlayerId(*seat));
        }
        mask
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
    fn policies_are_send_and_sync() {
        assert_send_sync::<Cover>();
        assert_send_sync::<Reply>();
        assert_send_sync::<DemonSupport>();
        assert_send_sync::<Respond>();
    }

    #[test]
    fn cover_frames_from_the_demon_pointer_and_goods_announce_the_cell() {
        let game = StaticGame {
            characters: vec![character()],
            rosters: vec![
                Roster(vec![CharacterId(0); 3]),
                Roster(vec![CharacterId(0); 3]),
            ],
            char_of: vec![vec![CharacterId(0); 3]; 2],
            align_of: vec![vec![Alignment::Evil, Alignment::Good, Alignment::Good]; 2],
            demon_of: vec![PlayerId(0), PlayerId(1)],
            good_count: vec![2, 2],
            evil_count: vec![1, 1],
        };
        let members = BitSet::from_ids(2, [RosterId(0), RosterId(1)]);
        let cells = CellPartition {
            cell_id: vec![vec![CellId(0), CellId(0)]; 3],
            members: vec![vec![members.clone()]; 3],
            cell_obs: vec![
                vec![obs(Some(PlayerId(0)))],
                vec![obs(None)],
                vec![obs(None)],
            ],
        };
        let table = CellTable::from_weights(&vec![vec![0.5, 0.5]; 3]);
        let view = WorkingView::default();
        let mut pool = SetPool::new();
        let evil = ctx(&game, &cells, &table, &view, PlayerId(0), 0);
        let said = Cover.talk(&evil, &mut pool);
        let TalkAction::Say(id) = said else {
            panic!("evil cover names the frame, got {said:?}");
        };
        assert_eq!(pool.get(id), &BitSet::from_ids(2, [RosterId(1)]));
        assert_eq!(Cover.vote(&evil), mask(&[1]));
        let banned = WorkingView {
            prefix: Transcript(vec![Statement::Said {
                player: PlayerId(0),
                message: id,
            }]),
            ..WorkingView::default()
        };
        let evil_banned = ctx(&game, &cells, &table, &banned, PlayerId(0), 0);
        assert_eq!(Cover.talk(&evil_banned, &mut pool), TalkAction::Silence);

        let good = ctx(&game, &cells, &table, &view, PlayerId(1), 0);
        let said = Cover.talk(&good, &mut pool);
        let TalkAction::Say(id) = said else {
            panic!("good cover announces the cell, got {said:?}");
        };
        assert_eq!(pool.get(id), &members);
    }

    #[test]
    fn reply_publishes_the_refutation_once() {
        let game = StaticGame {
            characters: vec![character()],
            rosters: vec![Roster(vec![CharacterId(0); 3]); 3],
            char_of: vec![vec![CharacterId(0); 3]; 3],
            align_of: vec![vec![Alignment::Good; 3]; 3],
            demon_of: vec![PlayerId(2); 3],
            good_count: vec![3; 3],
            evil_count: vec![0; 3],
        };
        let member_lists = [vec![0u32], vec![1], vec![2]];
        let cells = CellPartition {
            cell_id: vec![
                vec![CellId(0), CellId(1), CellId(2)],
                vec![CellId(0); 3],
                vec![CellId(0); 3],
            ],
            members: vec![
                member_lists
                    .iter()
                    .map(|ids| BitSet::from_ids(3, ids.iter().copied().map(RosterId)))
                    .collect(),
                vec![BitSet::from_ids(3, [RosterId(0), RosterId(1), RosterId(2)])],
                vec![BitSet::from_ids(3, [RosterId(0), RosterId(1), RosterId(2)])],
            ],
            cell_obs: vec![
                vec![obs(None), obs(None), obs(None)],
                vec![obs(None)],
                vec![obs(Some(PlayerId(2)))],
            ],
        };
        let table = CellTable::from_weights(&[vec![1.0, 0.0, 0.0], vec![1.0; 3], vec![1.0; 3]]);
        let mut pool = SetPool::new();
        let lie = pool.intern(BitSet::from_ids(3, [RosterId(1)]));
        let view = WorkingView {
            prefix: Transcript(vec![Statement::Said {
                player: PlayerId(2),
                message: lie,
            }]),
            ..WorkingView::default()
        };
        let me = ctx(&game, &cells, &table, &view, PlayerId(0), 0);
        let said = Reply.talk(&me, &mut pool);
        let TalkAction::Say(id) = said else {
            panic!("reply names the refutation, got {said:?}");
        };
        assert_eq!(
            pool.get(id),
            &BitSet::from_ids(3, [RosterId(0), RosterId(2)])
        );
        let banned = WorkingView {
            prefix: Transcript(vec![
                Statement::Said {
                    player: PlayerId(2),
                    message: lie,
                },
                Statement::Said {
                    player: PlayerId(0),
                    message: id,
                },
            ]),
            ..WorkingView::default()
        };
        let again = ctx(&game, &cells, &table, &banned, PlayerId(0), 0);
        assert_ne!(Reply.talk(&again, &mut pool), TalkAction::Say(id));
    }

    #[test]
    fn demon_support_approves_every_live_demon() {
        let game = StaticGame {
            characters: vec![character()],
            rosters: vec![Roster(vec![CharacterId(0); 3]); 2],
            char_of: vec![vec![CharacterId(0); 3]; 2],
            align_of: vec![vec![Alignment::Good; 3]; 2],
            demon_of: vec![PlayerId(0), PlayerId(1)],
            good_count: vec![3, 3],
            evil_count: vec![0, 0],
        };
        let cells = CellPartition {
            cell_id: vec![vec![CellId(0), CellId(0)]; 3],
            members: vec![vec![BitSet::from_ids(2, [RosterId(0), RosterId(1)])]; 3],
            cell_obs: vec![vec![obs(None)]; 3],
        };
        let table = CellTable::from_weights(&vec![vec![0.5, 0.5]; 3]);
        let view = WorkingView::default();
        let me = ctx(&game, &cells, &table, &view, PlayerId(2), 0);
        assert_eq!(
            DemonSupport.talk(&me, &mut SetPool::new()),
            TalkAction::Silence
        );
        assert_eq!(DemonSupport.vote(&me), mask(&[0, 1]));
    }

    fn five_player(align: Vec<Vec<Alignment>>, demons: Vec<PlayerId>) -> StaticGame {
        let n = 5;
        StaticGame {
            characters: vec![character()],
            rosters: vec![Roster(vec![CharacterId(0); n]); demons.len()],
            char_of: vec![vec![CharacterId(0); n]; demons.len()],
            align_of: align,
            demon_of: demons,
            good_count: Vec::new(),
            evil_count: Vec::new(),
        }
    }

    #[test]
    fn respond_singleton_guess_hedges_both_demon_blocs() {
        let game = five_player(
            vec![
                vec![
                    Alignment::Good,
                    Alignment::Evil,
                    Alignment::Good,
                    Alignment::Evil,
                    Alignment::Good,
                ],
                vec![
                    Alignment::Good,
                    Alignment::Good,
                    Alignment::Evil,
                    Alignment::Evil,
                    Alignment::Good,
                ],
                vec![
                    Alignment::Good,
                    Alignment::Good,
                    Alignment::Good,
                    Alignment::Evil,
                    Alignment::Evil,
                ],
            ],
            vec![PlayerId(1), PlayerId(2), PlayerId(3)],
        );
        let cells = CellPartition {
            cell_id: vec![
                vec![CellId(0), CellId(0), CellId(0)],
                vec![CellId(0), CellId(1), CellId(0)],
                vec![CellId(0), CellId(1), CellId(1)],
                vec![CellId(0), CellId(0), CellId(0)],
                vec![CellId(0), CellId(1), CellId(0)],
            ],
            members: vec![
                vec![BitSet::from_ids(3, [RosterId(0), RosterId(1)])],
                vec![
                    BitSet::from_ids(3, [RosterId(2)]),
                    BitSet::from_ids(3, [RosterId(1)]),
                ],
                vec![
                    BitSet::from_ids(3, [RosterId(0)]),
                    BitSet::from_ids(3, [RosterId(2)]),
                ],
                vec![BitSet::from_ids(3, [RosterId(2)])],
                vec![
                    BitSet::from_ids(3, [RosterId(0)]),
                    BitSet::from_ids(3, [RosterId(1)]),
                ],
            ],
            cell_obs: vec![
                vec![obs(None)],
                vec![obs(Some(PlayerId(1))), obs(None)],
                vec![obs(None), obs(Some(PlayerId(2)))],
                vec![obs(Some(PlayerId(3)))],
                vec![obs(None), obs(None)],
            ],
        };
        let table = CellTable::from_weights(&[
            vec![0.5, 0.5, 0.0],
            vec![0.0, 1.0, 1.0],
            vec![1.0, 0.0, 1.0],
            vec![0.0, 0.0, 1.0],
            vec![1.0, 1.0, 0.0],
        ]);
        let view = WorkingView::default();
        let me = ctx(&game, &cells, &table, &view, PlayerId(0), 0);
        let policy = Respond {
            guess: VoteGuess::Singleton,
        };
        assert_eq!(policy.vote(&me), mask(&[1, 2]));
    }

    #[test]
    fn respond_demon_support_guess_breaks_the_tie() {
        let align = vec![
            vec![
                Alignment::Good,
                Alignment::Evil,
                Alignment::Good,
                Alignment::Evil,
                Alignment::Evil,
            ],
            vec![
                Alignment::Good,
                Alignment::Good,
                Alignment::Evil,
                Alignment::Evil,
                Alignment::Evil,
            ],
        ];
        let game = five_player(align, vec![PlayerId(1), PlayerId(2)]);
        let both = BitSet::from_ids(2, [RosterId(0), RosterId(1)]);
        let cells = CellPartition {
            cell_id: vec![vec![CellId(0), CellId(0)]; 5],
            members: vec![vec![both]; 5],
            cell_obs: vec![
                vec![obs(None)],
                vec![obs(Some(PlayerId(1)))],
                vec![obs(Some(PlayerId(2)))],
                vec![obs(Some(PlayerId(3)))],
                vec![obs(Some(PlayerId(4)))],
            ],
        };
        let mut weights = vec![vec![0.5, 0.5]; 5];
        weights[0] = vec![0.8, 0.2];
        let table = CellTable::from_weights(&weights);
        let view = WorkingView::default();
        let me = ctx(&game, &cells, &table, &view, PlayerId(0), 0);
        let policy = Respond {
            guess: VoteGuess::DemonSupport,
        };
        assert_eq!(policy.vote(&me), mask(&[1]));
    }
}

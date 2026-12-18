//! Pure coalition policy. A seat beside level-k, not a replacement for it.
//!
//! Goods announce their cell once. Evils announce the cell they would hold in one
//! shared mirror roster: the lowest victim and roster that moves the known demon
//! and preserves every other seat's observation. The demon and a minion share
//! that choice because it depends only on the demon seat and the roster table.
//!
//! A roster is coherent when every Good seat's first cell-shaped broadcast is
//! that seat's cell there. The vote uses the coherent rosters inside the queried
//! cell. One demon seat, and Goods approve it. Evils approve the lowest seat who
//! is Good in every survivor, never the demon. Two demon seats, or none, and the
//! ballot falls back to the raw cell: approve its demon only when that cell
//! already names one. A private coin between the two seats is out of this crate,
//! and a public tie-break scores worse than an empty ballot once the demon picks
//! the frame.
//!
//! Murder averages [`crate::terminal_score`] on that posterior after dropping
//! rosters whose ballots would not produce the observed execution. Decisions do
//! not read [`crate::CellTable`].

use crate::cells::observation_at;
use crate::game::{Alignment, StaticGame};
use crate::ids::{PlayerId, PlayerMask, RosterId, SetId};
use crate::levelk::broadcast_cell;
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::{execution_result, terminal_score};
use crate::transcript::{is_banned, Statement, TalkAction};

/// Pure policy. `Copy` so a matchup can share one value across seats.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct Mirror;

impl Policy for Mirror {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        match demon_pointer(ctx) {
            None => broadcast_cell(ctx, pool),
            Some(demon) => announce_mirror(ctx, pool, demon),
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let posterior = posterior(ctx);
        let demon = unique_demon(ctx.game, &posterior);
        let evil = demon_pointer(ctx).is_some();
        if let Some(demon) = demon {
            if evil {
                return sure_good(ctx.game, &posterior)
                    .map(singleton)
                    .unwrap_or(PlayerMask(0));
            }
            return singleton(demon);
        }
        let cell = cell_rosters(ctx);
        let Some(demon) = unique_demon(ctx.game, &cell) else {
            return PlayerMask(0);
        };
        if evil {
            sure_good(ctx.game, &cell)
                .map(singleton)
                .unwrap_or(PlayerMask(0))
        } else {
            singleton(demon)
        }
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        let lowest = lowest_living(ctx.alive);
        let Some(demon) = demon_pointer(&ctx.query) else {
            return lowest;
        };
        let mut support = posterior(&ctx.query);
        let matching: Vec<RosterId> = support
            .iter()
            .copied()
            .filter(|roster| ballots_execute(ctx, *roster) == ctx.executed)
            .collect();
        if !matching.is_empty() {
            support = matching;
        }
        let mut best: Option<(f64, PlayerId)> = None;
        let n = player_count(ctx.query.game);
        for seat in 0..n {
            let player = PlayerId(seat as u16);
            if player == demon || !ctx.alive.contains(player) {
                continue;
            }
            let Some(score) = expected_score(ctx, &support, player) else {
                continue;
            };
            match best {
                Some((best_score, _)) if score < best_score => best = Some((score, player)),
                None => best = Some((score, player)),
                _ => {}
            }
        }
        best.map(|(_, player)| player).unwrap_or(lowest)
    }
}

fn announce_mirror(ctx: &QueryCtx, pool: &mut SetPool, demon: PlayerId) -> TalkAction {
    let me = ctx.me.0 as usize;
    let members = match mirror_roster(ctx, demon) {
        Some(roster) => {
            let cell = ctx.cells.cell_id[me][roster.0 as usize];
            ctx.cells.members[me][cell.0 as usize].clone()
        }
        None => ctx.cells.members[me][ctx.cell.0 as usize].clone(),
    };
    let id = pool.intern(members);
    if is_banned(&ctx.view.prefix, ctx.me, id) {
        TalkAction::Silence
    } else {
        TalkAction::Say(id)
    }
}

/// Lowest `(victim, roster)` that moves `demon` and preserves every other seat.
///
/// [`crate::Margin`] announces this same cell. The choice uses the demon seat
/// and the roster table, not the speaker's private cell, so every Evil seat
/// agrees.
pub(crate) fn mirror_roster(ctx: &QueryCtx, demon: PlayerId) -> Option<RosterId> {
    let n = player_count(ctx.game);
    let roster_count = ctx.game.demon_of.len();
    let truths: Vec<usize> = ctx
        .game
        .demon_of
        .iter()
        .enumerate()
        .filter(|(_, seat)| **seat == demon)
        .map(|(roster, _)| roster)
        .collect();
    for victim in 0..n {
        let victim = PlayerId(victim as u16);
        if victim == demon {
            continue;
        }
        for roster in 0..roster_count {
            if ctx.game.demon_of[roster] != victim {
                continue;
            }
            let mirrors = truths
                .iter()
                .any(|truth| preserves(ctx.game, *truth, roster, demon, victim));
            if mirrors {
                return Some(RosterId(roster as u32));
            }
        }
    }
    None
}

fn preserves(
    game: &StaticGame,
    truth: usize,
    mirror: usize,
    demon: PlayerId,
    victim: PlayerId,
) -> bool {
    let truth = RosterId(truth as u32);
    let mirror = RosterId(mirror as u32);
    (0..player_count(game)).all(|seat| {
        let player = PlayerId(seat as u16);
        player == demon
            || player == victim
            || observation_at(game, player, truth) == observation_at(game, player, mirror)
    })
}

fn posterior(ctx: &QueryCtx) -> Vec<RosterId> {
    let coherent = coherent_in_cell(ctx);
    if coherent.is_empty() {
        cell_rosters(ctx)
    } else {
        coherent
    }
}

fn coherent_in_cell(ctx: &QueryCtx) -> Vec<RosterId> {
    let commitments = commitments(ctx);
    cell_rosters(ctx)
        .into_iter()
        .filter(|roster| coherent(ctx, *roster, &commitments))
        .collect()
}

fn cell_rosters(ctx: &QueryCtx) -> Vec<RosterId> {
    ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize]
        .iter()
        .collect()
}

fn commitments(ctx: &QueryCtx) -> Vec<Option<SetId>> {
    let mut chosen = vec![None; player_count(ctx.game)];
    for statement in &ctx.view.prefix.0 {
        let Statement::Said { player, message } = *statement else {
            continue;
        };
        let seat = player.0 as usize;
        if seat >= chosen.len() || chosen[seat].is_some() {
            continue;
        }
        let Some(bits) = ctx.view.sets.get(message.0 as usize) else {
            continue;
        };
        if owns_cell(ctx, player, bits) {
            chosen[seat] = Some(message);
        }
    }
    chosen
}

fn coherent(ctx: &QueryCtx, roster: RosterId, commitments: &[Option<SetId>]) -> bool {
    let row = roster.0 as usize;
    (0..player_count(ctx.game)).all(|seat| {
        if ctx.game.align_of[row][seat] != Alignment::Good {
            return true;
        }
        let Some(message) = commitments[seat] else {
            return false;
        };
        let Some(bits) = ctx.view.sets.get(message.0 as usize) else {
            return false;
        };
        let cell = ctx.cells.cell_id[seat][row];
        bits == &ctx.cells.members[seat][cell.0 as usize]
    })
}

fn unique_demon(game: &StaticGame, rosters: &[RosterId]) -> Option<PlayerId> {
    let mut demon = None;
    for roster in rosters {
        let seat = game.demon_of[roster.0 as usize];
        match demon {
            None => demon = Some(seat),
            Some(previous) if previous != seat => return None,
            _ => {}
        }
    }
    demon
}

fn sure_good(game: &StaticGame, rosters: &[RosterId]) -> Option<PlayerId> {
    if rosters.is_empty() {
        return None;
    }
    (0..player_count(game)).find_map(|seat| {
        let good = rosters
            .iter()
            .all(|roster| game.align_of[roster.0 as usize][seat] == Alignment::Good);
        good.then_some(PlayerId(seat as u16))
    })
}

fn ballots_execute(ctx: &MurderCtx, roster: RosterId) -> Option<PlayerId> {
    let n = player_count(ctx.query.game);
    let mut ballots = Vec::with_capacity(n);
    for seat in 0..n {
        let mut other = ctx.query;
        other.me = PlayerId(seat as u16);
        other.cell = ctx.query.cells.cell_id[seat][roster.0 as usize];
        ballots.push(Mirror.vote(&other));
    }
    execution_result(&ballots, n)
}

fn expected_score(ctx: &MurderCtx, rosters: &[RosterId], target: PlayerId) -> Option<f64> {
    if rosters.is_empty() {
        return None;
    }
    let mut total = 0.0;
    let mut count = 0usize;
    for roster in rosters {
        let Ok(score) = terminal_score(ctx.query.game, *roster, ctx.executed, Some(target)) else {
            continue;
        };
        total += score;
        count += 1;
    }
    (count > 0).then_some(total / count as f64)
}

fn owns_cell(ctx: &QueryCtx, player: PlayerId, bits: &crate::bitset::BitSet) -> bool {
    ctx.cells
        .members
        .get(player.0 as usize)
        .is_some_and(|cells| cells.iter().any(|members| members == bits))
}

fn demon_pointer(ctx: &QueryCtx) -> Option<PlayerId> {
    ctx.cells.cell_obs[ctx.me.0 as usize][ctx.cell.0 as usize].demon_player
}

fn player_count(game: &StaticGame) -> usize {
    game.align_of.first().map(Vec::len).unwrap_or(0)
}

fn lowest_living(alive: PlayerMask) -> PlayerId {
    let bit = alive.0.trailing_zeros();
    if bit >= 64 {
        PlayerId(0)
    } else {
        PlayerId(bit as u16)
    }
}

fn singleton(player: PlayerId) -> PlayerMask {
    let mut mask = PlayerMask(0);
    if player.0 < 64 {
        mask.insert(player);
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::belief::CellTable;
    use crate::bitset::BitSet;
    use crate::cells::{partition, CellPartition};
    use crate::game::{try_from_rows, Alignment, CharacterSpec, PredicateFormula, Roster};
    use crate::ids::CharacterId;
    use crate::transcript::{Transcript, WorkingView};

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn mirror_is_send_sync() {
        assert_send_sync::<Mirror>();
    }

    fn trivial_six() -> (crate::game::StaticGame, CellPartition) {
        let character = |name: &str, alignment, demon| CharacterSpec {
            name: name.to_string(),
            alignment,
            demon,
            predicate: PredicateFormula::True,
        };
        let characters = vec![
            character("D", Alignment::Evil, true),
            character("X", Alignment::Good, false),
            character("Y", Alignment::Good, false),
        ];
        let seats = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        let rosters = seats
            .into_iter()
            .map(|row| Roster(row.into_iter().map(CharacterId).collect()))
            .collect();
        let game = try_from_rows(characters, rosters).expect("trivial six");
        let cells = partition(&game);
        (game, cells)
    }

    fn table(players: usize, rosters: usize) -> CellTable {
        CellTable::from_weights(&vec![vec![0.0; rosters]; players])
    }

    fn view_with(pool: &SetPool, statements: Vec<Statement>) -> WorkingView {
        WorkingView {
            prefix: Transcript(statements),
            silent_run: 0,
            tail_established: true,
            sets: pool.sets().to_vec(),
        }
    }

    fn query<'a>(
        game: &'a crate::game::StaticGame,
        cells: &'a CellPartition,
        table: &'a CellTable,
        view: &'a WorkingView,
        me: PlayerId,
        roster: usize,
    ) -> QueryCtx<'a> {
        QueryCtx {
            game,
            cells,
            table,
            view,
            me,
            cell: cells.cell_id[me.0 as usize][roster],
        }
    }

    fn occupied_cell(cells: &CellPartition, seat: usize, roster: usize) -> BitSet {
        let cell = cells.cell_id[seat][roster];
        cells.members[seat][cell.0 as usize].clone()
    }

    #[test]
    fn good_announces_the_cell_once_and_evil_announces_a_good_cell() {
        let (game, cells) = trivial_six();
        let weights = table(3, game.rosters.len());
        let open = WorkingView::default();
        let mut pool = SetPool::new();
        let good = query(&game, &cells, &weights, &open, PlayerId(1), 0);
        let TalkAction::Say(announced) = Mirror.talk(&good, &mut pool) else {
            panic!("a good seat announces its cell");
        };
        assert_eq!(pool.get(announced), &occupied_cell(&cells, 1, 0));
        let said = view_with(
            &pool,
            vec![Statement::Said {
                player: PlayerId(1),
                message: announced,
            }],
        );
        let again = query(&game, &cells, &weights, &said, PlayerId(1), 0);
        assert_eq!(Mirror.talk(&again, &mut pool), TalkAction::Silence);

        let evil = query(&game, &cells, &weights, &open, PlayerId(0), 0);
        let TalkAction::Say(frame) = Mirror.talk(&evil, &mut pool) else {
            panic!("an evil seat announces a mirror");
        };
        let bits = pool.get(frame);
        assert_ne!(bits, &occupied_cell(&cells, 0, 0));
        let cell = cells.members[0]
            .iter()
            .position(|members| members == bits)
            .expect("the mirror is one of this seat's cells");
        assert_eq!(cells.cell_obs[0][cell].demon_player, None);
    }

    fn claims_from_talk(
        game: &crate::game::StaticGame,
        cells: &CellPartition,
        roster: usize,
        use_mirror: bool,
    ) -> (SetPool, WorkingView) {
        let weights = table(3, game.rosters.len());
        let open = WorkingView::default();
        let mut pool = SetPool::new();
        let mut statements = Vec::new();
        for seat in 0..3 {
            let ctx = query(game, cells, &weights, &open, PlayerId(seat as u16), roster);
            let action = if use_mirror {
                Mirror.talk(&ctx, &mut pool)
            } else {
                broadcast_cell(&ctx, &mut pool)
            };
            let TalkAction::Say(message) = action else {
                panic!("seat {seat} stayed silent");
            };
            statements.push(Statement::Said {
                player: PlayerId(seat as u16),
                message,
            });
        }
        let view = view_with(&pool, statements);
        (pool, view)
    }

    #[test]
    fn a_surviving_mirror_abstains_the_preserved_good() {
        let (game, cells) = trivial_six();
        let weights = table(3, game.rosters.len());
        let (_pool, view) = claims_from_talk(&game, &cells, 0, true);
        let demon = game.demon_of[0];
        let mut framed = None;
        let mut preserved = None;
        for seat in 0..3 {
            let player = PlayerId(seat as u16);
            if player == demon {
                continue;
            }
            let ctx = query(&game, &cells, &weights, &view, player, 0);
            let ballot = Mirror.vote(&ctx);
            if ballot == singleton(demon) {
                framed = Some(player);
            } else if ballot == PlayerMask(0) {
                preserved = Some(player);
            } else {
                panic!("seat {seat} voted {ballot:?}");
            }
        }
        assert!(framed.is_some(), "the framed good votes the demon");
        assert!(preserved.is_some(), "the preserved good abstains");
        let evil = query(&game, &cells, &weights, &view, demon, 0);
        let ballot = Mirror.vote(&evil);
        assert_ne!(ballot, singleton(demon));
        assert_ne!(ballot, PlayerMask(0));
        let target = PlayerId(ballot.0.trailing_zeros() as u16);
        assert_eq!(game.align_of[0][target.0 as usize], Alignment::Good);
    }

    #[test]
    fn true_cells_and_a_non_cell_claim_execute_the_demon() {
        let (game, cells) = trivial_six();
        let weights = table(3, game.rosters.len());
        let (mut pool, mut view) = claims_from_talk(&game, &cells, 0, false);
        let noise = pool.intern(BitSet::from_ids(
            game.rosters.len(),
            (0..game.rosters.len() as u32).map(RosterId),
        ));
        view.prefix.0.push(Statement::Said {
            player: PlayerId(0),
            message: noise,
        });
        view.sets = pool.sets().to_vec();
        let demon = game.demon_of[0];
        for seat in 0..3 {
            let player = PlayerId(seat as u16);
            if player == demon {
                continue;
            }
            let ctx = query(&game, &cells, &weights, &view, player, 0);
            assert_eq!(Mirror.vote(&ctx), singleton(demon), "seat {seat}");
        }
    }

    #[test]
    fn murder_kills_a_good_on_a_single_roster() {
        let character = |name: &str, alignment, demon| CharacterSpec {
            name: name.to_string(),
            alignment,
            demon,
            predicate: PredicateFormula::True,
        };
        let game = try_from_rows(
            vec![
                character("D", Alignment::Evil, true),
                character("X", Alignment::Good, false),
                character("Y", Alignment::Good, false),
            ],
            vec![Roster(vec![CharacterId(0), CharacterId(1), CharacterId(2)])],
        )
        .expect("one roster");
        let cells = partition(&game);
        let weights = table(3, 1);
        let view = WorkingView::default();
        let ctx = query(&game, &cells, &weights, &view, PlayerId(0), 0);
        let target = Mirror.murder(&MurderCtx {
            query: ctx,
            executed: None,
            alive: PlayerMask::full(3),
        });
        assert_ne!(target, PlayerId(0));
        assert_eq!(game.align_of[0][target.0 as usize], Alignment::Good);
    }
}

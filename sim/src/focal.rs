//! Public-cell policy. A seat beside level-k, not a replacement for it.
//!
//! Good seats announce their cell, then refute a broadcast the cell misses.
//! Evil seats announce one of their own cells, chosen so the public focal name
//! is the demon as rarely as possible, or stay silent. The vote is that focal
//! name: one singleton every follower can compute from the transcript. Murder
//! reweights the queried cell and never drops a roster in it.
//!
//! Decisions do not read [`crate::CellTable`]. Talk reads broadcast bits from
//! the pool. The vote and the murder read them from [`crate::WorkingView::sets`],
//! which [`crate::play`] fills before the ballot.

use crate::bitset::BitSet;
use crate::game::{Alignment, StaticGame};
use crate::ids::{CellId, PlayerId, PlayerMask, RosterId, SetId};
use crate::levelk::broadcast_cell;
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::transcript::{is_banned, Statement, TalkAction, WorkingView};

/// Weight of "this speaker announced their true cell" on one roster.
const HIT: f64 = 0.9;

/// Weight of any other broadcast. Positive, so a cell roster stays in support.
const MISS: f64 = 0.1;

/// Pure policy. `Copy` so a matchup can share one value across seats.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct Focal;

impl Policy for Focal {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        match demon_pointer(ctx) {
            None => good_talk(ctx, pool),
            Some(demon) => evil_talk(ctx, pool, demon),
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let focal = focal_seat(ctx.game, transcript_announcements(ctx));
        match demon_pointer(ctx) {
            None => match focal {
                Some(seat) => singleton(seat),
                None => PlayerMask(0),
            },
            Some(demon) => match focal {
                Some(seat) if seat != demon => singleton(seat),
                _ => singleton(lowest_other(demon, player_count(ctx.game))),
            },
        }
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        let Some(demon) = demon_pointer(&ctx.query) else {
            return lowest_living(ctx.alive);
        };
        let weights = posterior(&ctx.query);
        let mut best: Option<(f64, PlayerId)> = None;
        for seat in 0..player_count(ctx.query.game) {
            let player = PlayerId(seat as u16);
            if !ctx.alive.contains(player) || player == demon {
                continue;
            }
            let score = good_mass(ctx.query.game, &weights, player);
            best = prefer(best, score, player);
        }
        best.map(|(_, player)| player).unwrap_or_else(|| {
            if ctx.alive.contains(demon) {
                demon
            } else {
                lowest_living(ctx.alive)
            }
        })
    }
}

fn good_talk(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    let announced = broadcast_cell(ctx, pool);
    if let TalkAction::Say(_) = announced {
        return announced;
    }
    let mine = &ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize];
    for statement in &ctx.view.prefix.0 {
        let Statement::Said { message, .. } = *statement else {
            continue;
        };
        let bits = pool.get(message).clone();
        if mine.intersects(&bits) {
            continue;
        }
        let refutation = cells_missing(ctx, &bits);
        let id = pool.intern(refutation);
        if !is_banned(&ctx.view.prefix, ctx.me, id) {
            return TalkAction::Say(id);
        }
    }
    TalkAction::Silence
}

fn evil_talk(ctx: &QueryCtx, pool: &mut SetPool, demon: PlayerId) -> TalkAction {
    let me = ctx.me.0 as usize;
    let mut ranked = vec![(hit_count(ctx, demon, None), 0u8, None)];
    for cell in 0..ctx.cells.members[me].len() {
        ranked.push((
            hit_count(ctx, demon, Some(CellId(cell as u32))),
            1,
            Some(cell as u32),
        ));
    }
    ranked.sort_by_key(|&(hits, kind, cell)| (hits, kind, cell.unwrap_or(0)));
    for (_, _, cell) in ranked {
        let Some(cell) = cell else {
            return TalkAction::Silence;
        };
        let id = pool.intern(ctx.cells.members[me][cell as usize].clone());
        if !is_banned(&ctx.view.prefix, ctx.me, id) {
            return TalkAction::Say(id);
        }
    }
    TalkAction::Silence
}

/// Rosters in the shared demon prior whose focal name is `demon`.
fn hit_count(ctx: &QueryCtx, demon: PlayerId, claim: Option<CellId>) -> u32 {
    let me = ctx.me.0 as usize;
    let mut hits = 0u32;
    for (roster, seat_demon) in ctx.game.demon_of.iter().copied().enumerate() {
        if seat_demon != demon {
            continue;
        }
        let mut announcements = Vec::new();
        for seat in 0..player_count(ctx.game) {
            if seat == me {
                if let Some(cell) = claim {
                    announcements.push((ctx.me, ctx.cells.members[me][cell.0 as usize].clone()));
                }
                continue;
            }
            let cell = ctx.cells.cell_id[seat][roster];
            announcements.push((
                PlayerId(seat as u16),
                ctx.cells.members[seat][cell.0 as usize].clone(),
            ));
        }
        if focal_seat(ctx.game, announcements) == Some(demon) {
            hits += 1;
        }
    }
    hits
}

fn transcript_announcements(ctx: &QueryCtx) -> Vec<(PlayerId, BitSet)> {
    let n = player_count(ctx.game);
    let mut latest = vec![None; n];
    for statement in &ctx.view.prefix.0 {
        let Statement::Said { player, message } = *statement else {
            continue;
        };
        let seat = player.0 as usize;
        if seat >= n {
            continue;
        }
        let bits = message_bits(ctx.view, message);
        if owns_cell(ctx, player, bits) {
            latest[seat] = Some(bits.clone());
        }
    }
    latest
        .into_iter()
        .enumerate()
        .filter_map(|(seat, set)| set.map(|set| (PlayerId(seat as u16), set)))
        .collect()
}

fn focal_seat(game: &StaticGame, mut kept: Vec<(PlayerId, BitSet)>) -> Option<PlayerId> {
    while kept.len() >= 2 {
        let mut conflicts = vec![0usize; kept.len()];
        let mut any = false;
        for left in 0..kept.len() {
            for right in (left + 1)..kept.len() {
                if !kept[left].1.intersects(&kept[right].1) {
                    conflicts[left] += 1;
                    conflicts[right] += 1;
                    any = true;
                }
            }
        }
        if !any {
            break;
        }
        let mut drop_at = 0;
        for index in 1..kept.len() {
            let worse = conflicts[index] > conflicts[drop_at]
                || (conflicts[index] == conflicts[drop_at] && kept[index].0 > kept[drop_at].0);
            if worse {
                drop_at = index;
            }
        }
        kept.remove(drop_at);
    }
    if kept.is_empty() {
        return None;
    }
    let mut intersection = kept[0].1.clone();
    for (_, set) in kept.iter().skip(1) {
        intersection = intersection.and(set);
    }
    if intersection.count() == 0 {
        return None;
    }
    Some(demon_mode(game, &intersection))
}

fn demon_mode(game: &StaticGame, intersection: &BitSet) -> PlayerId {
    let mut best_count = 0usize;
    let mut best = PlayerId(0);
    for seat in 0..player_count(game) {
        let player = PlayerId(seat as u16);
        let count = intersection
            .iter()
            .filter(|roster| game.demon_of[roster.0 as usize] == player)
            .count();
        if seat == 0 || count > best_count || (count == best_count && player < best) {
            best_count = count;
            best = player;
        }
    }
    best
}

fn posterior(ctx: &QueryCtx) -> Vec<f64> {
    let roster_count = ctx.game.demon_of.len();
    let mut weights = vec![0.0; roster_count];
    let members = &ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize];
    let count = members.count();
    if count == 0 {
        return weights;
    }
    let share = 1.0 / count as f64;
    for roster in members.iter() {
        weights[roster.0 as usize] = share;
    }
    for statement in &ctx.view.prefix.0 {
        let Statement::Said { player, message } = *statement else {
            continue;
        };
        let bits = message_bits(ctx.view, message);
        for roster in members.iter() {
            let cell = ctx.cells.cell_id[player.0 as usize][roster.0 as usize];
            let true_cell = &ctx.cells.members[player.0 as usize][cell.0 as usize];
            let factor = if true_cell == bits { HIT } else { MISS };
            weights[roster.0 as usize] *= factor;
        }
    }
    let sum: f64 = weights.iter().sum();
    if sum > 0.0 {
        for weight in &mut weights {
            *weight /= sum;
        }
    }
    weights
}

fn good_mass(game: &StaticGame, weights: &[f64], seat: PlayerId) -> f64 {
    weights
        .iter()
        .enumerate()
        .filter(|(roster, weight)| {
            **weight > 0.0
                && game
                    .align_of
                    .get(*roster)
                    .and_then(|row| row.get(seat.0 as usize))
                    == Some(&Alignment::Good)
        })
        .map(|(_, weight)| *weight)
        .sum()
}

fn prefer(best: Option<(f64, PlayerId)>, score: f64, player: PlayerId) -> Option<(f64, PlayerId)> {
    match best {
        None => Some((score, player)),
        Some((best_score, best_id)) => {
            let tied = (score - best_score).abs() <= 1e-9 * (1.0 + best_score.abs());
            if tied && player < best_id || !tied && score > best_score {
                Some((score, player))
            } else {
                Some((best_score, best_id))
            }
        }
    }
}

fn cells_missing(ctx: &QueryCtx, message: &BitSet) -> BitSet {
    let me = ctx.me.0 as usize;
    let ids = ctx.cells.cell_id[me]
        .iter()
        .enumerate()
        .filter_map(|(roster, cell)| {
            let members = &ctx.cells.members[me][cell.0 as usize];
            if members.intersects(message) {
                None
            } else {
                Some(RosterId(roster as u32))
            }
        });
    BitSet::from_ids(ctx.cells.cell_id[me].len(), ids)
}

fn owns_cell(ctx: &QueryCtx, player: PlayerId, bits: &BitSet) -> bool {
    ctx.cells
        .members
        .get(player.0 as usize)
        .is_some_and(|cells| cells.iter().any(|members| members == bits))
}

fn demon_pointer(ctx: &QueryCtx) -> Option<PlayerId> {
    ctx.cells.cell_obs[ctx.me.0 as usize][ctx.cell.0 as usize].demon_player
}

fn message_bits(view: &WorkingView, message: SetId) -> &BitSet {
    view.sets.get(message.0 as usize).unwrap_or_else(|| {
        panic!(
            "set id {} is not on the working view ({} sets copied)",
            message.0,
            view.sets.len()
        )
    })
}

fn player_count(game: &StaticGame) -> usize {
    game.align_of.first().map(Vec::len).unwrap_or(0)
}

fn lowest_other(demon: PlayerId, n: usize) -> PlayerId {
    (0..n)
        .map(|seat| PlayerId(seat as u16))
        .find(|player| *player != demon)
        .unwrap_or(demon)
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
    use crate::cells::{CellPartition, Observation};
    use crate::game::{Character, Roster, StaticGame};
    use crate::ids::{CellId, CharacterId};
    use crate::transcript::Transcript;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn focal_is_send_sync() {
        assert_send_sync::<Focal>();
    }

    fn obs(demon: Option<PlayerId>) -> Observation {
        Observation {
            character: CharacterId(0),
            predicate_holds: false,
            demon_player: demon,
        }
    }

    fn character(alignment: Alignment) -> Character {
        Character {
            name: "C".to_string(),
            alignment,
            demon: alignment == Alignment::Evil,
            predicate: BitSet::from_ids(0, Vec::<RosterId>::new()),
        }
    }

    fn bits(width: usize, ids: &[u32]) -> BitSet {
        BitSet::from_ids(width, ids.iter().copied().map(RosterId))
    }

    fn game(demon_of: &[u16], align: &[&[Alignment]]) -> StaticGame {
        let roster_count = demon_of.len();
        let n = align.first().map(|row| row.len()).unwrap_or(0);
        StaticGame {
            characters: vec![character(Alignment::Good), character(Alignment::Evil)],
            rosters: vec![Roster(vec![CharacterId(0); n]); roster_count],
            char_of: vec![vec![CharacterId(0); n]; roster_count],
            align_of: align.iter().map(|row| row.to_vec()).collect(),
            demon_of: demon_of.iter().copied().map(PlayerId).collect(),
            good_count: vec![0; roster_count],
            evil_count: vec![0; roster_count],
        }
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

    /// Three singleton cells. A refutation of `{2}` from cell `{0}` is `{0, 1}`.
    fn three_cells() -> (StaticGame, CellPartition, CellTable) {
        let good = Alignment::Good;
        let row = [good, good, good];
        let game = game(&[0, 0, 1], &[&row, &row, &row]);
        let members = vec![bits(3, &[0]), bits(3, &[1]), bits(3, &[2])];
        let cells = CellPartition {
            cell_id: vec![vec![CellId(0), CellId(1), CellId(2)]],
            members: vec![members],
            cell_obs: vec![vec![obs(None); 3]],
        };
        let table = table(1, 3);
        (game, cells, table)
    }

    #[test]
    fn good_announces_the_cell_then_a_refutation_then_silence() {
        let (game, cells, table) = three_cells();
        let mut pool = SetPool::new();
        let open = WorkingView::default();
        let ctx = query(&game, &cells, &table, &open, PlayerId(0), 0);
        let TalkAction::Say(cell_id) = Focal.talk(&ctx, &mut pool) else {
            panic!("an unsaid cell is announced");
        };
        assert_eq!(pool.get(cell_id), &bits(3, &[0]));

        let foreign = pool.intern(bits(3, &[2]));
        let said_cell = view_with(
            &pool,
            vec![
                Statement::Said {
                    player: PlayerId(0),
                    message: cell_id,
                },
                Statement::Said {
                    player: PlayerId(1),
                    message: foreign,
                },
            ],
        );
        let ctx = query(&game, &cells, &table, &said_cell, PlayerId(0), 0);
        let TalkAction::Say(refutation) = Focal.talk(&ctx, &mut pool) else {
            panic!("a disjoint broadcast is refuted");
        };
        assert_eq!(pool.get(refutation), &bits(3, &[0, 1]));

        let mut statements = said_cell.prefix.0.clone();
        statements.push(Statement::Said {
            player: PlayerId(0),
            message: refutation,
        });
        let done = view_with(&pool, statements);
        let ctx = query(&game, &cells, &table, &done, PlayerId(0), 0);
        assert_eq!(Focal.talk(&ctx, &mut pool), TalkAction::Silence);
    }

    /// Seat 0 says `{0}`, seat 1 says `{1}`. The higher id is dropped.
    fn opposed_cells() -> (StaticGame, CellPartition, CellTable, SetPool, WorkingView) {
        let good = Alignment::Good;
        let game = game(&[2, 0], &[&[good, good, good], &[good, good, good]]);
        let cells = CellPartition {
            cell_id: vec![vec![CellId(0), CellId(0)], vec![CellId(0), CellId(0)]],
            members: vec![vec![bits(2, &[0])], vec![bits(2, &[1])]],
            cell_obs: vec![vec![obs(None)], vec![obs(None)]],
        };
        let mut pool = SetPool::new();
        let left = pool.intern(bits(2, &[0]));
        let right = pool.intern(bits(2, &[1]));
        let view = view_with(
            &pool,
            vec![
                Statement::Said {
                    player: PlayerId(0),
                    message: left,
                },
                Statement::Said {
                    player: PlayerId(1),
                    message: right,
                },
            ],
        );
        (game, cells, table(2, 2), pool, view)
    }

    #[test]
    fn disjoint_announcements_drop_the_higher_conflict_id() {
        let (game, cells, table, _pool, view) = opposed_cells();
        let good = query(&game, &cells, &table, &view, PlayerId(0), 0);
        assert_eq!(Focal.vote(&good), singleton(PlayerId(2)));
    }

    #[test]
    fn two_cells_of_one_transcript_vote_the_same_singleton() {
        let (game, cells, table, _pool, view) = opposed_cells();
        let left = query(&game, &cells, &table, &view, PlayerId(0), 0);
        let right = query(&game, &cells, &table, &view, PlayerId(1), 0);
        assert_eq!(Focal.vote(&left), Focal.vote(&right));
        assert_eq!(Focal.vote(&left), singleton(PlayerId(2)));
    }

    #[test]
    fn evil_votes_the_lowest_other_id_when_the_focal_seat_is_the_demon() {
        let (game, cells, table, _pool, view) = opposed_cells();
        let mut evil_obs = cells;
        evil_obs.cell_obs[0][0].demon_player = Some(PlayerId(2));
        let evil = query(&game, &evil_obs, &table, &view, PlayerId(0), 0);
        assert_eq!(Focal.vote(&evil), singleton(PlayerId(0)));
    }

    #[test]
    fn murder_keeps_a_roster_whose_true_cell_was_not_broadcast() {
        let game = game(
            &[0, 0],
            &[
                &[Alignment::Evil, Alignment::Evil, Alignment::Evil],
                &[Alignment::Evil, Alignment::Evil, Alignment::Good],
            ],
        );
        let cells = CellPartition {
            cell_id: vec![
                vec![CellId(0), CellId(0)],
                vec![CellId(0), CellId(1)],
                vec![CellId(0), CellId(0)],
            ],
            members: vec![
                vec![bits(2, &[0, 1])],
                vec![bits(2, &[0]), bits(2, &[1])],
                vec![bits(2, &[0, 1])],
            ],
            cell_obs: vec![
                vec![obs(Some(PlayerId(0)))],
                vec![obs(None), obs(None)],
                vec![obs(None)],
            ],
        };
        let mut pool = SetPool::new();
        let mismatched = pool.intern(bits(2, &[0]));
        let view = view_with(
            &pool,
            vec![Statement::Said {
                player: PlayerId(1),
                message: mismatched,
            }],
        );
        let weights = table(3, 2);
        let ctx = query(&game, &cells, &weights, &view, PlayerId(0), 0);
        let target = Focal.murder(&MurderCtx {
            query: ctx,
            executed: None,
            alive: PlayerMask::full(3),
        });
        assert_eq!(target, PlayerId(2));
    }
}

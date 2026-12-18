//! Consistency-based diagnosis. A seat beside level-k, not a replacement for it.
//!
//! Every seat announces its own cell once. A roster in the queried cell is scored
//! by how many speakers asserted a set that misses it. Silence is not an
//! assertion. The support is the rosters with the fewest such speakers, when that
//! number is at most the most evils in the roster table. A larger minimum keeps
//! the whole cell.
//!
//! Goods approve the demon when the support names one, and the lower of two demon
//! seats when the table has a single evil. Any other split is an empty ballot.
//! Evils never follow that key: one demon seat, and they approve the lowest seat
//! who is Good throughout the support; otherwise they approve nobody.
//!
//! Murder minimizes the average terminal score on the support. Decisions do not
//! read [`crate::CellTable`].

use crate::bitset::BitSet;
use crate::game::{Alignment, StaticGame};
use crate::ids::{PlayerId, PlayerMask, RosterId};
use crate::levelk::broadcast_cell;
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::terminal_score;
use crate::transcript::{Statement, TalkAction};

/// Pure policy. `Copy` so a matchup can share one value across seats.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct Diagnose;

impl Policy for Diagnose {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        broadcast_cell(ctx, pool)
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let live = support(ctx);
        let demons = demon_seats(ctx.game, &live);
        let evil = demon_pointer(ctx).is_some();
        if demons.len() == 1 {
            let demon = demons[0];
            if evil {
                return sure_good(ctx.game, &live)
                    .map(singleton)
                    .unwrap_or(PlayerMask(0));
            }
            return singleton(demon);
        }
        if !evil && demons.len() == 2 && max_evil(ctx.game) == 1 {
            return singleton(demons[0]);
        }
        PlayerMask(0)
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        let lowest = lowest_living(ctx.alive);
        let Some(demon) = demon_pointer(&ctx.query) else {
            return lowest;
        };
        let live = support(&ctx.query);
        let mut best: Option<(f64, PlayerId)> = None;
        for seat in 0..player_count(ctx.query.game) {
            let player = PlayerId(seat as u16);
            if player == demon || !ctx.alive.contains(player) {
                continue;
            }
            let Some(score) = expected_score(ctx, &live, player) else {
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

fn support(ctx: &QueryCtx) -> Vec<RosterId> {
    let cell = cell_rosters(ctx);
    if cell.is_empty() {
        return cell;
    }
    let said = broadcasts(ctx);
    let counts: Vec<usize> = cell
        .iter()
        .map(|roster| liar_count(&said, *roster))
        .collect();
    let best = counts.iter().copied().min().unwrap_or(0);
    if best > usize::from(max_evil(ctx.game)) {
        return cell;
    }
    cell.into_iter()
        .zip(counts)
        .filter(|(_, count)| *count == best)
        .map(|(roster, _)| roster)
        .collect()
}

fn broadcasts(ctx: &QueryCtx) -> Vec<(PlayerId, BitSet)> {
    let mut said = Vec::new();
    for statement in &ctx.view.prefix.0 {
        let Statement::Said { player, message } = *statement else {
            continue;
        };
        let Some(bits) = ctx.view.sets.get(message.0 as usize) else {
            continue;
        };
        said.push((player, bits.clone()));
    }
    said
}

/// Speakers with at least one readable broadcast. A speaker is a liar at `roster`
/// when any of those sets misses it.
fn liar_count(said: &[(PlayerId, BitSet)], roster: RosterId) -> usize {
    let mut speakers = Vec::new();
    for (player, _) in said {
        if !speakers.contains(player) {
            speakers.push(*player);
        }
    }
    speakers
        .into_iter()
        .filter(|player| {
            said.iter()
                .any(|(speaker, bits)| speaker == player && !bits.contains(roster))
        })
        .count()
}

fn max_evil(game: &StaticGame) -> u16 {
    game.evil_count.iter().copied().max().unwrap_or(0)
}

fn cell_rosters(ctx: &QueryCtx) -> Vec<RosterId> {
    ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize]
        .iter()
        .collect()
}

fn demon_seats(game: &StaticGame, rosters: &[RosterId]) -> Vec<PlayerId> {
    let mut seats = Vec::new();
    for roster in rosters {
        let demon = game.demon_of[roster.0 as usize];
        if !seats.contains(&demon) {
            seats.push(demon);
        }
    }
    seats.sort();
    seats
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

fn demon_pointer(ctx: &QueryCtx) -> Option<PlayerId> {
    ctx.cells.cell_obs[ctx.me.0 as usize][ctx.cell.0 as usize].demon_player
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
    use crate::cells::{partition, CellPartition};
    use crate::game::{try_from_rows, Alignment, CharacterSpec, PredicateFormula, Roster};
    use crate::ids::{CellId, CharacterId};
    use crate::pool::SetPool;
    use crate::transcript::{Transcript, WorkingView};

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn diagnose_is_send_sync() {
        assert_send_sync::<Diagnose>();
    }

    fn character(name: &str, alignment: Alignment, demon: bool) -> CharacterSpec {
        CharacterSpec {
            name: name.to_string(),
            alignment,
            demon,
            predicate: PredicateFormula::True,
        }
    }

    fn two_demons() -> (StaticGame, CellPartition) {
        let characters = vec![
            character("D", Alignment::Evil, true),
            character("X", Alignment::Good, false),
            character("Y", Alignment::Good, false),
        ];
        let rosters = vec![
            Roster(vec![CharacterId(0), CharacterId(1), CharacterId(2)]),
            Roster(vec![CharacterId(1), CharacterId(0), CharacterId(2)]),
        ];
        let game = try_from_rows(characters, rosters).expect("two rosters");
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
        game: &'a StaticGame,
        cells: &'a CellPartition,
        weights: &'a CellTable,
        view: &'a WorkingView,
        me: PlayerId,
        roster: usize,
    ) -> QueryCtx<'a> {
        QueryCtx {
            game,
            cells,
            table: weights,
            view,
            me,
            cell: cells.cell_id[me.0 as usize][roster],
        }
    }

    fn both_rosters(game: &StaticGame) -> (SetPool, WorkingView) {
        let mut pool = SetPool::new();
        let everything = pool.intern(BitSet::from_ids(
            game.rosters.len(),
            (0..game.rosters.len() as u32).map(RosterId),
        ));
        let view = view_with(
            &pool,
            vec![Statement::Said {
                player: PlayerId(2),
                message: everything,
            }],
        );
        (pool, view)
    }

    #[test]
    fn two_consistent_demons_take_the_lower_id_and_evil_abstains() {
        let (game, mut cells) = two_demons();
        let weights = table(3, game.rosters.len());
        let (_pool, view) = both_rosters(&game);
        let good = query(&game, &cells, &weights, &view, PlayerId(2), 0);
        assert_eq!(Diagnose.vote(&good), singleton(PlayerId(0)));

        let both = BitSet::from_ids(game.rosters.len(), [RosterId(0), RosterId(1)]);
        cells.members[0] = vec![both];
        cells.cell_id[0] = vec![CellId(0), CellId(0)];
        cells.cell_obs[0] = vec![crate::cells::Observation {
            character: CharacterId(0),
            predicate_holds: true,
            demon_player: Some(PlayerId(0)),
        }];
        let evil = query(&game, &cells, &weights, &view, PlayerId(0), 0);
        assert_eq!(Diagnose.vote(&evil), PlayerMask(0));
    }

    #[test]
    fn one_liar_names_the_demon() {
        let (game, cells) = two_demons();
        let weights = table(3, game.rosters.len());
        let mut pool = SetPool::new();
        let misses_both = pool.intern(BitSet::from_ids(game.rosters.len(), Vec::<RosterId>::new()));
        let only_truth = pool.intern(BitSet::from_ids(game.rosters.len(), [RosterId(0)]));
        let view = view_with(
            &pool,
            vec![
                Statement::Said {
                    player: PlayerId(1),
                    message: misses_both,
                },
                Statement::Said {
                    player: PlayerId(0),
                    message: only_truth,
                },
            ],
        );
        let good = query(&game, &cells, &weights, &view, PlayerId(2), 0);
        assert_eq!(Diagnose.vote(&good), singleton(PlayerId(0)));
    }

    #[test]
    fn murder_kills_a_good_before_a_minion() {
        let characters = vec![
            character("D", Alignment::Evil, true),
            character("M", Alignment::Evil, false),
            character("X", Alignment::Good, false),
            character("Y", Alignment::Good, false),
        ];
        let game = try_from_rows(
            characters,
            vec![Roster(vec![
                CharacterId(0),
                CharacterId(1),
                CharacterId(2),
                CharacterId(3),
            ])],
        )
        .expect("one roster");
        let cells = partition(&game);
        let weights = table(4, 1);
        let view = WorkingView {
            prefix: Transcript::default(),
            silent_run: 0,
            tail_established: true,
            sets: Vec::new(),
        };
        let ctx = query(&game, &cells, &weights, &view, PlayerId(0), 0);
        let target = Diagnose.murder(&MurderCtx {
            query: ctx,
            executed: None,
            alive: PlayerMask::full(4),
        });
        assert_eq!(target, PlayerId(2));
        assert_eq!(game.align_of[0][target.0 as usize], Alignment::Good);
    }
}

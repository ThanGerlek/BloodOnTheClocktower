//! Soft band around the best-supported rosters. A seat beside level-k, not a replacement for it.
//!
//! Goods refute a broadcast the cell misses, and otherwise announce the cell
//! once. Evils announce the cell they would hold in [`crate::mirror::mirror_roster`].
//! A speaker adds at most one point to a roster, and only when some set they
//! broadcast contains it. Claims that are not a cell still count. The band is
//! every roster in the queried cell within `M` points of the best score, where
//! `M` is the number of players who never broadcast. Silence widens the band.
//! It does not name a demon.
//!
//! A Good approves the band's demon when every roster in it names the same seat.
//! Otherwise the Good approves the lowest seat who is Evil throughout the band,
//! and otherwise submits an empty ballot. The unique demon comes first, so a
//! known demon is not passed over for a lower minion. An Evil seat never
//! approves the demon. It approves the lowest seat who is Good throughout the
//! band, or nobody.
//!
//! Murder averages [`crate::terminal_score`] on the band. It does not drop a
//! roster because the ballots would have differed, and it does not leave the
//! cell. Decisions do not read [`crate::CellTable`].

use crate::bitset::BitSet;
use crate::game::{Alignment, StaticGame};
use crate::ids::{PlayerId, PlayerMask, RosterId};
use crate::levelk::broadcast_cell;
use crate::mirror::mirror_roster;
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::terminal_score;
use crate::transcript::{is_banned, Statement, TalkAction};

/// Pure policy. `Copy` so a matchup can share one value across seats.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct Margin;

impl Policy for Margin {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        match demon_pointer(ctx) {
            None => good_talk(ctx, pool),
            Some(demon) => announce_mirror(ctx, pool, demon),
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let live = band(ctx);
        if let Some(demon) = demon_pointer(ctx) {
            return sure_good(ctx.game, &live, demon)
                .map(singleton)
                .unwrap_or(PlayerMask(0));
        }
        if let Some(demon) = unique_demon(ctx.game, &live) {
            return singleton(demon);
        }
        always_evil(ctx.game, &live)
            .map(singleton)
            .unwrap_or(PlayerMask(0))
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        let Some(demon) = demon_pointer(&ctx.query) else {
            return lowest_living(ctx.alive);
        };
        let fallback = lowest_other(ctx.alive, demon);
        let live = band(&ctx.query);
        if live.is_empty() {
            return fallback;
        }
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
        best.map(|(_, player)| player).unwrap_or(fallback)
    }
}

fn good_talk(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    let mine = &ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize];
    for statement in &ctx.view.prefix.0 {
        let Statement::Said { message, .. } = *statement else {
            continue;
        };
        let bits = pool.get(message);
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

/// Rosters in the cell whose speaker-score is within `M` of the best.
///
/// `M` is the number of players with no broadcast. A point is one speaker, not
/// one message: a later refutation does not raise a roster the cell already covered.
fn band(ctx: &QueryCtx) -> Vec<RosterId> {
    let cell = cell_rosters(ctx);
    if cell.is_empty() {
        return cell;
    }
    let n = player_count(ctx.game);
    let mut hit = vec![vec![false; cell.len()]; n];
    let mut spoke = vec![false; n];
    for statement in &ctx.view.prefix.0 {
        let Statement::Said { player, message } = *statement else {
            continue;
        };
        let seat = player.0 as usize;
        if seat >= n {
            continue;
        }
        spoke[seat] = true;
        let Some(bits) = ctx.view.sets.get(message.0 as usize) else {
            continue;
        };
        for (index, roster) in cell.iter().enumerate() {
            if bits.contains(*roster) {
                hit[seat][index] = true;
            }
        }
    }
    let scores: Vec<i32> = (0..cell.len())
        .map(|index| (0..n).filter(|seat| hit[*seat][index]).count() as i32)
        .collect();
    let best = scores.iter().copied().max().unwrap_or(0);
    let missing = spoke.iter().filter(|said| !**said).count() as i32;
    cell.into_iter()
        .enumerate()
        .filter(|(index, _)| scores[*index] >= best - missing)
        .map(|(_, roster)| roster)
        .collect()
}

fn cell_rosters(ctx: &QueryCtx) -> Vec<RosterId> {
    ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize]
        .iter()
        .collect()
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

fn always_evil(game: &StaticGame, rosters: &[RosterId]) -> Option<PlayerId> {
    if rosters.is_empty() {
        return None;
    }
    (0..player_count(game)).find_map(|seat| {
        let evil = rosters
            .iter()
            .all(|roster| game.align_of[roster.0 as usize][seat] == Alignment::Evil);
        evil.then_some(PlayerId(seat as u16))
    })
}

fn sure_good(game: &StaticGame, rosters: &[RosterId], demon: PlayerId) -> Option<PlayerId> {
    if rosters.is_empty() {
        return None;
    }
    (0..player_count(game)).find_map(|seat| {
        let player = PlayerId(seat as u16);
        if player == demon {
            return None;
        }
        let good = rosters
            .iter()
            .all(|roster| game.align_of[roster.0 as usize][seat] == Alignment::Good);
        good.then_some(player)
    })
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

fn disjoint(members: &BitSet, message: &BitSet) -> bool {
    members.iter().all(|roster| !message.contains(roster))
}

fn knows_complement(ctx: &QueryCtx, message: &BitSet) -> BitSet {
    let me = ctx.me.0 as usize;
    let cell_ids = &ctx.cells.cell_id[me];
    let ids = cell_ids.iter().enumerate().filter_map(|(roster, cell)| {
        let members = &ctx.cells.members[me][cell.0 as usize];
        disjoint(members, message).then_some(RosterId(roster as u32))
    });
    BitSet::from_ids(cell_ids.len(), ids)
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

fn lowest_other(alive: PlayerMask, demon: PlayerId) -> PlayerId {
    let mut rest = alive;
    if rest.contains(demon) {
        rest.remove(demon);
    }
    if rest.0 == 0 {
        demon
    } else {
        lowest_living(rest)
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
    use crate::ids::CharacterId;
    use crate::transcript::{Transcript, WorkingView};

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn margin_is_send_sync() {
        assert_send_sync::<Margin>();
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

    /// Claims each seat would open with, before hearing anyone else.
    fn opening_claims(
        game: &crate::game::StaticGame,
        cells: &CellPartition,
        roster: usize,
    ) -> (SetPool, WorkingView) {
        let weights = table(3, game.rosters.len());
        let open = WorkingView::default();
        let mut pool = SetPool::new();
        let mut statements = Vec::new();
        for seat in 0..3 {
            let ctx = query(game, cells, &weights, &open, PlayerId(seat as u16), roster);
            let TalkAction::Say(message) = Margin.talk(&ctx, &mut pool) else {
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
        let (_pool, view) = opening_claims(&game, &cells, 0);
        let demon = game.demon_of[0];
        let mut framed = None;
        let mut preserved = None;
        for seat in 0..3 {
            let player = PlayerId(seat as u16);
            if player == demon {
                continue;
            }
            let ctx = query(&game, &cells, &weights, &view, player, 0);
            let ballot = Margin.vote(&ctx);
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
        let ballot = Margin.vote(&evil);
        assert_ne!(ballot, singleton(demon));
        assert_ne!(ballot, PlayerMask(0));
        let target = PlayerId(ballot.0.trailing_zeros() as u16);
        assert_eq!(game.align_of[0][target.0 as usize], Alignment::Good);
    }

    #[test]
    fn a_silent_good_keeps_the_frame_inside_the_band() {
        let (game, cells) = trivial_six();
        let weights = table(3, game.rosters.len());
        let (pool, full) = opening_claims(&game, &cells, 0);
        let demon = game.demon_of[0];
        let framed = (0..3)
            .map(|seat| PlayerId(seat as u16))
            .find(|player| {
                *player != demon
                    && Margin.vote(&query(&game, &cells, &weights, &full, *player, 0))
                        == singleton(demon)
            })
            .expect("a framed good");
        let preserved = (0..3)
            .map(|seat| PlayerId(seat as u16))
            .find(|player| *player != demon && *player != framed)
            .expect("a preserved good");
        let quiet: Vec<Statement> = full
            .prefix
            .0
            .into_iter()
            .filter(|statement| match statement {
                Statement::Said { player, .. } => *player != framed,
                Statement::Silence => true,
            })
            .collect();
        let view = view_with(&pool, quiet);
        let ballot = Margin.vote(&query(&game, &cells, &weights, &view, preserved, 0));
        if ballot != PlayerMask(0) {
            let target = PlayerId(ballot.0.trailing_zeros() as u16);
            assert_eq!(
                game.align_of[0][target.0 as usize],
                Alignment::Evil,
                "a one-point frame must not name a good"
            );
        }
    }

    #[test]
    fn a_non_cell_claim_adds_a_point_and_silence_keeps_both_demons() {
        let (game, cells) = trivial_six();
        let weights = table(3, game.rosters.len());
        let mut pool = SetPool::new();
        let listener = PlayerId(2);
        let pointed = pool.intern(BitSet::from_ids(game.rosters.len(), [RosterId(0)]));
        let other = pool.intern(BitSet::from_ids(game.rosters.len(), [RosterId(1)]));
        assert!(
            cells.members[listener.0 as usize]
                .iter()
                .all(|members| members != pool.get(pointed)),
            "the claim is not a cell"
        );
        let heard = view_with(
            &pool,
            vec![
                Statement::Said {
                    player: PlayerId(0),
                    message: pointed,
                },
                Statement::Said {
                    player: PlayerId(1),
                    message: other,
                },
                Statement::Said {
                    player: listener,
                    message: other,
                },
            ],
        );
        let ctx = query(&game, &cells, &weights, &heard, listener, 0);
        assert_eq!(Margin.vote(&ctx), singleton(PlayerId(0)));

        let widened = view_with(
            &pool,
            vec![Statement::Said {
                player: PlayerId(0),
                message: pointed,
            }],
        );
        let ctx = query(&game, &cells, &weights, &widened, listener, 0);
        assert_eq!(Margin.vote(&ctx), PlayerMask(0));
    }

    #[test]
    fn good_refutes_a_disjoint_claim_before_the_cell() {
        let (game, cells) = trivial_six();
        let weights = table(3, game.rosters.len());
        let mut pool = SetPool::new();
        let lie = pool.intern(BitSet::from_ids(game.rosters.len(), [RosterId(4)]));
        let said = view_with(
            &pool,
            vec![Statement::Said {
                player: PlayerId(0),
                message: lie,
            }],
        );
        let ctx = query(&game, &cells, &weights, &said, PlayerId(1), 0);
        let TalkAction::Say(message) = Margin.talk(&ctx, &mut pool) else {
            panic!("a disjoint claim is answered");
        };
        assert_ne!(pool.get(message), &occupied_cell(&cells, 1, 0));
        assert!(disjoint(&occupied_cell(&cells, 1, 0), pool.get(lie)));
    }
}

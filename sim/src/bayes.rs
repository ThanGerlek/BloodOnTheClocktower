//! Bayes: a policy that infers the roster from what was said, without being told
//! which policies the other seats run.
//!
//! The opponent model is generic. A speaker's message has a likelihood given the
//! roster, and that likelihood depends only on the speaker's own cell and alignment:
//!
//! - A Good seat says its own cell with probability `tau`, and otherwise a
//!   uniformly random claim of the form "my seat holds this Good character with
//!   this predicate bit". `tau` is unknown. The posterior is kept over a small
//!   grid of values and summed out.
//! - An Evil seat lies with probability [`EVIL_LIE`] (the same kind of random
//!   claim), tells the truth with probability [`EVIL_TRUTH`], and otherwise says
//!   something off the list.
//! - Every message has at least [`FLOOR`] likelihood, so no roster is ever deleted
//!   by an off-script sentence.
//!
//! Each broadcast is treated as an independent observation. The 1/|speakers| draw
//! factor is dropped, and so is silence. The belief table is not read: the
//! posterior is rebuilt from the cell and the public transcript on every call, so
//! the policy stays a pure function of the context.
//!
//! Other seats' ballots and the demon's murder are predicted by the same model,
//! run from their cells: a Good seat approves the likeliest demon, an Evil seat
//! approves the likeliest Good seat that is neither itself nor the demon, and the
//! demon kills the living non-demon it thinks likeliest Good. Our own ballot and
//! murder maximize expected utility against those predictions.
//!
//! Talk is simple for Good seats: announce the cell once. An Evil seat waits until
//! someone else has spoken. It then scores silence and each Good-shaped claim by
//! the expected utility of the transcript that results, under the same model of how
//! the other seats will vote, and says the best one once.

use std::collections::HashMap;

use crate::bitset::BitSet;
use crate::cells::CellPartition;
use crate::game::{Alignment, StaticGame};
use crate::ids::{CellId, PlayerId, PlayerMask, RosterId};
use crate::levelk::{broadcast_cell, player_count};
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::{execution_result, terminal_score};
use crate::transcript::{is_banned, Statement, TalkAction, Transcript};

/// Truthfulness grid for Good seats.
const TAUS: [f64; 3] = [0.1, 0.5, 0.9];
/// Chance an Evil seat says a random Good-shaped claim.
const EVIL_LIE: f64 = 0.8;
/// Chance an Evil seat says its own cell.
const EVIL_TRUTH: f64 = 0.05;
/// Likelihood added to every message, so no roster is ever ruled out by talk.
const FLOOR: f64 = 1e-3;

/// See the module documentation.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub struct Bayes;

impl Policy for Bayes {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        if !me_is_evil(ctx) {
            return broadcast_cell(ctx, pool);
        }
        let me = ctx.me;
        let spoke = ctx
            .view
            .prefix
            .0
            .iter()
            .any(|s| matches!(s, Statement::Said { player, .. } if *player == me));
        if spoke {
            return TalkAction::Silence;
        }
        let heard = ctx.view.prefix.0.iter().any(|s| {
            matches!(s, Statement::Said { player, .. } if *player != me)
        });
        if !heard {
            return TalkAction::Silence;
        }
        let mine = Beliefs::new(ctx.game, ctx.cells, pool.sets(), &ctx.view.prefix)
            .posterior(me, ctx.cell);
        let ids: Vec<_> = claim_family(ctx.game, me)
            .into_iter()
            .map(|claim| pool.intern(claim))
            .filter(|id| !is_banned(&ctx.view.prefix, me, *id))
            .collect();
        let sets = pool.sets();
        let mut best = (
            talk_value(ctx, sets, &ctx.view.prefix, &mine),
            TalkAction::Silence,
        );
        for id in ids {
            let mut prefix = ctx.view.prefix.clone();
            prefix.0.push(Statement::Said {
                player: me,
                message: id,
            });
            let value = talk_value(ctx, sets, &prefix, &mine);
            if value > best.0 {
                best = (value, TalkAction::Say(id));
            }
        }
        best.1
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let n = player_count(ctx.game);
        let belief = Beliefs::new(ctx.game, ctx.cells, &ctx.view.sets, &ctx.view.prefix);
        let mine = belief.posterior(ctx.me, ctx.cell);
        let evil = me_is_evil(ctx);
        let mut ballots = Vec::new();
        for roster in support(&mine) {
            ballots.push((roster, belief.others_ballots(roster, ctx.me)));
        }
        let mut best_mask = PlayerMask(0);
        let mut best_value = f64::NEG_INFINITY;
        for bits in 0..(1u64 << n) {
            let mask = PlayerMask(bits);
            let mut value = 0.0;
            for (roster, others) in &ballots {
                let mut row = others.clone();
                row[ctx.me.0 as usize] = mask;
                let executed = execution_result(&row, n);
                let score = belief.expected_score(*roster, executed);
                value += mine[*roster] * utility(score, evil);
            }
            if value > best_value {
                best_value = value;
                best_mask = mask;
            }
        }
        best_mask
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        let q = &ctx.query;
        let belief = Beliefs::new(q.game, q.cells, &q.view.sets, &q.view.prefix);
        let mine = belief.posterior(q.me, q.cell);
        let n = player_count(q.game);
        let mut best: Option<(f64, PlayerId)> = None;
        for seat in 0..n {
            let target = PlayerId(seat as u16);
            if target == q.me || !ctx.alive.contains(target) {
                continue;
            }
            let mut value = 0.0;
            for roster in support(&mine) {
                let score = terminal_score(
                    q.game,
                    RosterId(roster as u32),
                    ctx.executed,
                    Some(target),
                )
                .unwrap_or(0.5);
                value += mine[roster] * utility(score, true);
            }
            if best.is_none_or(|(v, _)| value > v) {
                best = Some((value, target));
            }
        }
        best.map(|(_, target)| target).unwrap_or(q.me)
    }
}

/// Evil's expected utility if `prefix` is the public transcript, under the model.
fn talk_value(ctx: &QueryCtx, sets: &[BitSet], prefix: &Transcript, mine: &[f64]) -> f64 {
    let belief = Beliefs::new(ctx.game, ctx.cells, sets, prefix);
    let n = player_count(ctx.game);
    let mut value = 0.0;
    for roster in support(mine) {
        let ballots = belief.others_ballots(roster, PlayerId(u16::MAX));
        let executed = execution_result(&ballots, n);
        value += mine[roster] * utility(belief.expected_score(roster, executed), true);
    }
    value
}

fn utility(score: f64, evil: bool) -> f64 {
    if evil {
        1.0 - score
    } else {
        score
    }
}

fn me_is_evil(ctx: &QueryCtx) -> bool {
    let obs = ctx.cells.cell_obs[ctx.me.0 as usize][ctx.cell.0 as usize];
    ctx.game.characters[obs.character.0 as usize].alignment == Alignment::Evil
}

fn support(weights: &[f64]) -> Vec<usize> {
    (0..weights.len()).filter(|k| weights[*k] > 0.0).collect()
}

/// Every non-empty "seat holds this Good character, predicate bit `b`" set.
fn claim_family(game: &StaticGame, seat: PlayerId) -> Vec<BitSet> {
    let width = game.rosters.len();
    let seat = seat.0 as usize;
    let mut family = Vec::new();
    for (c, character) in game.characters.iter().enumerate() {
        if character.alignment != Alignment::Good {
            continue;
        }
        for bit in [true, false] {
            let ids = (0..width)
                .filter(|k| {
                    game.char_of[*k][seat].0 as usize == c
                        && character.predicate.contains(RosterId(*k as u32)) == bit
                })
                .map(|k| RosterId(k as u32));
            let set = BitSet::from_ids(width, ids);
            if set.count() > 0 {
                family.push(set);
            }
        }
    }
    family
}

struct Beliefs<'a> {
    game: &'a StaticGame,
    cells: &'a CellPartition,
    sets: &'a [BitSet],
    prefix: &'a Transcript,
    families: Vec<Vec<BitSet>>,
    cache: std::cell::RefCell<HashMap<(u16, u32), Vec<f64>>>,
}

impl<'a> Beliefs<'a> {
    fn new(
        game: &'a StaticGame,
        cells: &'a CellPartition,
        sets: &'a [BitSet],
        prefix: &'a Transcript,
    ) -> Self {
        let families = (0..player_count(game))
            .map(|seat| claim_family(game, PlayerId(seat as u16)))
            .collect();
        Self {
            game,
            cells,
            sets,
            prefix,
            families,
            cache: Default::default(),
        }
    }

    /// Likelihood that `speaker` says `said` at roster `k`, given Good-truthfulness `tau`.
    fn likelihood(&self, speaker: usize, k: usize, said: &BitSet, tau: f64) -> f64 {
        let own = &self.cells.members[speaker][self.cells.cell_id[speaker][k].0 as usize];
        let family = &self.families[speaker];
        let in_family = family.iter().any(|claim| claim == said);
        let random = if in_family {
            1.0 / family.len() as f64
        } else {
            0.0
        };
        let truthful = if said == own { 1.0 } else { 0.0 };
        let model = match self.game.align_of[k][speaker] {
            Alignment::Good => tau * truthful + (1.0 - tau) * random,
            Alignment::Evil => EVIL_LIE * random + EVIL_TRUTH * truthful,
        };
        model + FLOOR
    }

    /// Weight on each roster for `seat` in `cell`, zero outside the cell. Sums to 1.
    fn posterior(&self, seat: PlayerId, cell: CellId) -> Vec<f64> {
        let key = (seat.0, cell.0);
        if let Some(hit) = self.cache.borrow().get(&key) {
            return hit.clone();
        }
        let members = &self.cells.members[seat.0 as usize][cell.0 as usize];
        let width = self.game.rosters.len();
        let mut weights = vec![[0.0f64; TAUS.len()]; width];
        for k in members.iter() {
            weights[k.0 as usize] = [1.0; TAUS.len()];
        }
        for statement in &self.prefix.0 {
            let Statement::Said { player, message } = *statement else {
                continue;
            };
            if player == seat {
                continue;
            }
            let Some(said) = self.sets.get(message.0 as usize) else {
                continue;
            };
            for k in members.iter() {
                let k = k.0 as usize;
                for (t, tau) in TAUS.iter().enumerate() {
                    weights[k][t] *= self.likelihood(player.0 as usize, k, said, *tau);
                }
            }
            let total: f64 = weights.iter().flatten().sum();
            if total > 0.0 {
                for row in weights.iter_mut() {
                    for w in row.iter_mut() {
                        *w /= total;
                    }
                }
            }
        }
        let mut out: Vec<f64> = weights.iter().map(|row| row.iter().sum()).collect();
        let total: f64 = out.iter().sum();
        if total > 0.0 {
            out.iter_mut().for_each(|w| *w /= total);
        }
        self.cache.borrow_mut().insert(key, out.clone());
        out
    }

    fn demon_credence(&self, weights: &[f64], seat: usize) -> f64 {
        (0..weights.len())
            .filter(|k| self.game.demon_of[*k].0 as usize == seat)
            .map(|k| weights[k])
            .sum()
    }

    fn good_credence(&self, weights: &[f64], seat: usize) -> f64 {
        (0..weights.len())
            .filter(|k| self.game.align_of[*k][seat] == Alignment::Good)
            .map(|k| weights[k])
            .sum()
    }

    /// Ballot a seat in `cell` is predicted to cast.
    fn predicted_ballot(&self, seat: usize, cell: CellId, demon: PlayerId, evil: bool) -> PlayerMask {
        let weights = self.posterior(PlayerId(seat as u16), cell);
        let n = player_count(self.game);
        let mut best: Option<(f64, usize)> = None;
        for target in 0..n {
            let score = if evil {
                if target == seat || target == demon.0 as usize {
                    continue;
                }
                self.good_credence(&weights, target)
            } else {
                self.demon_credence(&weights, target)
            };
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, target));
            }
        }
        let mut mask = PlayerMask(0);
        if let Some((_, target)) = best {
            mask.insert(PlayerId(target as u16));
        }
        mask
    }

    /// Predicted ballots of every seat at roster `k`. The slot for `skip` is empty.
    fn others_ballots(&self, k: usize, skip: PlayerId) -> Vec<PlayerMask> {
        let n = player_count(self.game);
        (0..n)
            .map(|seat| {
                if seat == skip.0 as usize {
                    return PlayerMask(0);
                }
                let cell = self.cells.cell_id[seat][k];
                let evil = self.game.align_of[k][seat] == Alignment::Evil;
                self.predicted_ballot(seat, cell, self.game.demon_of[k], evil)
            })
            .collect()
    }

    /// Score at roster `k` given the execution, with the demon's murder predicted
    /// by the same model when the demon survives.
    fn expected_score(&self, k: usize, executed: Option<PlayerId>) -> f64 {
        let game = self.game;
        let roster = RosterId(k as u32);
        let demon = game.demon_of[k];
        if executed == Some(demon) {
            return terminal_score(game, roster, executed, None).unwrap_or(1.0);
        }
        let demon_cell = self.cells.cell_id[demon.0 as usize][k];
        let weights = self.posterior(demon, demon_cell);
        let n = player_count(game);
        let mut best: Option<(f64, usize)> = None;
        for target in 0..n {
            if target == demon.0 as usize || executed == Some(PlayerId(target as u16)) {
                continue;
            }
            let score = self.good_credence(&weights, target);
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, target));
            }
        }
        let target = best.map(|(_, t)| PlayerId(t as u16));
        terminal_score(game, roster, executed, target).unwrap_or(0.5)
    }
}

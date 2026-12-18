//! Execution tally, terminal score, and utilities.
//!
//! Demon execution scores 1 before any living-Good proportion is considered. The
//! Evil-majority test runs after the murder, not between execution and murder.
//! `executed == None` is nobody, not seat 0.

use crate::game::{Alignment, StaticGame};
use crate::ids::{PlayerId, PlayerMask, RosterId};

/// Why [`terminal_score`] rejected a pair of outcomes.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum ScoreError {
    /// The demon was executed and a murder target was also supplied.
    MurderAfterDemonExecution {
        /// Executed demon.
        executed: PlayerId,
        /// Target that should not have been chosen.
        murdered: PlayerId,
    },
    /// The demon is still alive and no murder target was supplied.
    MissingMurder {
        /// Living demon.
        demon: PlayerId,
    },
    /// `murdered` is the executed player, or is outside the post-execution living set.
    IllegalMurderTarget {
        /// Execution result, if someone was executed.
        executed: Option<PlayerId>,
        /// Target that is not a legal murder.
        murdered: PlayerId,
    },
}

/// Player executed by `ballots`, or `None` if nobody is.
///
/// The tally of seat `p` is the number of masks whose bit `p` is set. The result
/// is the unique seat whose tally is strictly above every other tally and at
/// least half the players (`tally * 2 >= player_count`). Otherwise `None`.
/// For `player_count == 5` the threshold is 3. For `player_count == 4` it is 2.
///
/// Preconditions: `ballots` has length `player_count`, and every mask has only
/// bits in `0..player_count`. The engine rejects other masks as
/// [`crate::PlayError::IllegalVote`] before it calls this function.
pub fn execution_result(ballots: &[PlayerMask], player_count: usize) -> Option<PlayerId> {
    let mut tallies = vec![0u32; player_count];
    for ballot in ballots {
        let mut bits = ballot.0;
        let mut seat = 0usize;
        while bits != 0 && seat < player_count {
            if bits & 1 == 1 {
                tallies[seat] += 1;
            }
            bits >>= 1;
            seat += 1;
        }
    }
    let mut best_tally = 0u32;
    let mut best_seat = 0usize;
    let mut tied = false;
    let mut any = false;
    for (seat, &tally) in tallies.iter().enumerate() {
        if !any || tally > best_tally {
            best_tally = tally;
            best_seat = seat;
            tied = false;
            any = true;
        } else if tally == best_tally {
            tied = true;
        }
    }
    if any && !tied && best_tally as usize * 2 >= player_count {
        Some(PlayerId(best_seat as u16))
    } else {
        None
    }
}

/// Score of a finished execution and, when the demon lives, a murder.
///
/// Derive the living set from the full player set. If `executed` is `Some`,
/// clear that seat. If that seat is the demon, `murdered` must be `None` and the
/// score is `1`. The living-Good proportion on that play is not the score.
///
/// Otherwise `murdered` must be `Some`, distinct from `executed`, and still
/// living. Clear that seat too. If living Evil then strictly outnumbers living
/// Good, the score is `0`. A tie is the proportion, which is `1/2`. Otherwise the
/// score is living Good over living players. Do not apply the Evil-majority test
/// before the murder. `N >= 3` and at most two deaths, so the denominator is
/// positive.
///
/// The return value is that ratio as `f64`. `1` and `0` and `1/2` are exact.
pub fn terminal_score(
    game: &StaticGame,
    roster: RosterId,
    executed: Option<PlayerId>,
    murdered: Option<PlayerId>,
) -> Result<f64, ScoreError> {
    let row = roster.0 as usize;
    let demon = game.demon_of[row];
    let align = &game.align_of[row];
    let mut living = vec![true; align.len()];
    if let Some(executed_player) = executed {
        let index = executed_player.0 as usize;
        if index < living.len() {
            living[index] = false;
        }
        if executed_player == demon {
            return match murdered {
                Some(murdered) => Err(ScoreError::MurderAfterDemonExecution {
                    executed: executed_player,
                    murdered,
                }),
                None => Ok(1.0),
            };
        }
    }
    let Some(murdered) = murdered else {
        return Err(ScoreError::MissingMurder { demon });
    };
    let index = murdered.0 as usize;
    let still_living = index < living.len() && living[index];
    if executed == Some(murdered) || !still_living {
        return Err(ScoreError::IllegalMurderTarget { executed, murdered });
    }
    living[index] = false;
    let mut good = 0u32;
    let mut evil = 0u32;
    for (seat, alive) in living.iter().enumerate() {
        if !alive {
            continue;
        }
        match align[seat] {
            Alignment::Good => good += 1,
            Alignment::Evil => evil += 1,
        }
    }
    if evil > good {
        Ok(0.0)
    } else if good == evil {
        Ok(0.5)
    } else {
        Ok(f64::from(good) / f64::from(good + evil))
    }
}

/// Utility of each seat, in [`PlayerId`] order, including dead seats.
///
/// Good characters receive `score`. Evil characters receive `1 - score`.
/// Alignment is `align_of[roster]`, not whether the seat is alive.
#[allow(unused_variables)]
pub fn utilities(game: &StaticGame, roster: RosterId, score: f64) -> Vec<f64> {
    game.align_of[roster.0 as usize]
        .iter()
        .map(|alignment| match alignment {
            Alignment::Good => score,
            Alignment::Evil => 1.0 - score,
        })
        .collect()
}

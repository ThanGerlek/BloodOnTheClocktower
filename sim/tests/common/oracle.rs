//! Naive tally, score, and pure-strategy likelihood. Loops and counts, not bit tricks.

use sim::{Alignment, PlayerId, PlayerMask, ScoreError, Statement, StaticGame, TalkAction};

/// Unique strict plurality at or above half the players, or nobody.
pub fn execution(ballots: &[PlayerMask], player_count: usize) -> Option<PlayerId> {
    let mut tally = vec![0usize; player_count];
    for ballot in ballots {
        for seat in 0..player_count {
            if ballot.contains(PlayerId(seat as u16)) {
                tally[seat] += 1;
            }
        }
    }
    let mut best: Option<usize> = None;
    let mut best_tally = 0usize;
    let mut unique = false;
    for (seat, votes) in tally.iter().copied().enumerate() {
        if votes > best_tally {
            best = Some(seat);
            best_tally = votes;
            unique = true;
        } else if votes == best_tally {
            unique = false;
        }
    }
    if unique && best_tally * 2 >= player_count {
        best.map(|seat| PlayerId(seat as u16))
    } else {
        None
    }
}

/// Demon execution scores 1. Otherwise the living-Good proportion after the murder,
/// or 0 when living Evil strictly outnumbers living Good.
pub fn terminal(
    game: &StaticGame,
    roster: sim::RosterId,
    executed: Option<PlayerId>,
    murdered: Option<PlayerId>,
) -> Result<f64, ScoreError> {
    let row = roster.0 as usize;
    let demon = game.demon_of[row];
    let seats = game.align_of[row].len();
    if executed == Some(demon) {
        return match murdered {
            Some(target) => Err(ScoreError::MurderAfterDemonExecution {
                executed: demon,
                murdered: target,
            }),
            None => Ok(1.0),
        };
    }
    let Some(target) = murdered else {
        return Err(ScoreError::MissingMurder { demon });
    };
    if executed == Some(target) || target.0 as usize >= seats {
        return Err(ScoreError::IllegalMurderTarget {
            executed,
            murdered: target,
        });
    }
    let mut good = 0usize;
    let mut evil = 0usize;
    for (seat, alignment) in game.align_of[row].iter().enumerate() {
        let player = PlayerId(seat as u16);
        if executed == Some(player) || player == target {
            continue;
        }
        match alignment {
            Alignment::Good => good += 1,
            Alignment::Evil => evil += 1,
        }
    }
    if evil > good {
        Ok(0.0)
    } else {
        Ok(good as f64 / (good + evil) as f64)
    }
}

/// Utility by character alignment, dead seats included.
pub fn utilities(game: &StaticGame, roster: sim::RosterId, score: f64) -> Vec<f64> {
    game.align_of[roster.0 as usize]
        .iter()
        .map(|alignment| match alignment {
            Alignment::Good => score,
            Alignment::Evil => 1.0 - score,
        })
        .collect()
}

/// `Some(1)` or `Some(1/|S|)`, or `None` when the roster is dropped.
pub fn statement_likelihood(actions: &[TalkAction], statement: &Statement) -> Option<f64> {
    let speakers: Vec<usize> = actions
        .iter()
        .enumerate()
        .filter_map(|(seat, action)| match action {
            TalkAction::Say(_) => Some(seat),
            TalkAction::Silence => None,
        })
        .collect();
    match statement {
        Statement::Silence => {
            if speakers.is_empty() {
                Some(1.0)
            } else {
                None
            }
        }
        Statement::Said { player, message } => {
            let seat = player.0 as usize;
            if !speakers.contains(&seat) {
                return None;
            }
            match actions.get(seat) {
                Some(TalkAction::Say(said)) if said == message => Some(1.0 / speakers.len() as f64),
                _ => None,
            }
        }
    }
}

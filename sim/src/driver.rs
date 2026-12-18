//! Several plays that share nothing but a pool template and a draw stream.
//!
//! Each play clones `pool` and does not write the clone back. Interns during a
//! play are invisible to the next play. [`crate::SetId`] values stored on policies
//! must already be interned in the template, or they will not name the same bits
//! in the clone. The stage cap lives here, as an argument, and is not a field of
//! the engine or the agent.

use crate::draw::Draw;
use crate::engine::{play, PlayError, Run, SeatSpec};
use crate::game::StaticGame;
use crate::ids::PlayerId;
use crate::pool::SetPool;

/// One play, reduced to what a batch compares.
#[derive(Clone, Debug)]
pub struct BatchPlaySummary {
    /// `Some` when the play completed. `None` when it capped.
    pub score: Option<f64>,
    /// Published execution result when the play completed.
    ///
    /// `None` on a completed play means nobody was executed. `None` on a capped
    /// play means execution was not reached. Read [`Self::capped`] to tell them apart.
    pub executed: Option<PlayerId>,
    /// Stored prefix length. Intervening silences count. The tail does not.
    pub prefix_len: usize,
    /// Whether this play is [`crate::Run::Capped`].
    pub capped: bool,
}

/// Run `plays` independent plays.
///
/// Draw calls continue across plays in order. Each play follows the draw contract
/// of [`crate::play`]: one roster index, then one speaker index per round in which
/// someone spoke. The first [`Err`] aborts the batch. Later plays are not run. A
/// capped play is an `Ok` summary with `capped` set, not an error.
pub fn batch(
    game: &StaticGame,
    pool: &SetPool,
    seats: &[SeatSpec<'_>],
    draw: &mut dyn Draw,
    plays: usize,
    stage_cap: u32,
) -> Result<Vec<BatchPlaySummary>, PlayError> {
    let mut summaries = Vec::with_capacity(plays);
    for _ in 0..plays {
        let mut play_pool = pool.clone();
        let summary = match play(game, &mut play_pool, seats, draw, stage_cap)? {
            Run::Completed(done) => BatchPlaySummary {
                score: Some(done.score),
                executed: done.executed,
                prefix_len: done.prefix.0.len(),
                capped: false,
            },
            Run::Capped(done) => BatchPlaySummary {
                score: None,
                executed: None,
                prefix_len: done.prefix.0.len(),
                capped: true,
            },
        };
        summaries.push(summary);
    }
    Ok(summaries)
}

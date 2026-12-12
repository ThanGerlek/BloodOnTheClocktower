//! One play. The engine owns the roster, the round log, and the ballots.
//!
//! It does not hand an agent the roster id, another player's submissions, another
//! player's ballot, or the murder target. Bans are derived from the prefix by
//! [`crate::is_banned`]. There is no ban cache on [`Engine`].

use crate::belief::CellTable;
use crate::cells::{CellPartition, Observation};
use crate::draw::Draw;
use crate::game::StaticGame;
use crate::ids::{CellId, PlayerId, PlayerMask, RosterId};
use crate::policy::Policy;
use crate::pool::SetPool;
use crate::transcript::{Statement, TalkAction, Transcript};

/// Phase of a play. The tail is not a phase. It is a flag on the deliberation view.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Phase {
    /// Collecting deliberation stages.
    Deliberation,
    /// Ballots, then the public execution result.
    Execution,
    /// The demon chooses a living player. Skipped when the demon was executed.
    Murder,
    /// Score has been assigned.
    Terminal,
}

/// World state of one play.
///
/// A value built for a fixture starts deliberation as follows: `transcript` empty,
/// `round_log` empty, `votes` all `None`, `executed` and `murdered` and `score`
/// all `None`, `alive` equal to [`PlayerMask::full`]`(N)`, `phase` equal to
/// [`Phase::Deliberation`], `tail_established` false, and `silent_run` 0.
/// [`play`] is what maintains those fields. There is no second copy of the ban list.
#[derive(Clone, Debug)]
pub struct Engine {
    /// Roster drawn for this play.
    pub roster: RosterId,
    /// Stored prefix. Not the working silent run, and not the infinite tail.
    pub transcript: Transcript,
    /// One inner vector per collected deliberation stage, seats in [`PlayerId`] order.
    ///
    /// Includes submissions that were not broadcast, and includes trailing silent
    /// rounds later dropped from [`Self::transcript`]. Lookahead queries are not
    /// stages and are not logged.
    pub round_log: Vec<Vec<TalkAction>>,
    /// Ballots. `None` until that seat has voted.
    pub votes: Vec<Option<PlayerMask>>,
    /// Published execution result. `None` means nobody, including before execution.
    pub executed: Option<PlayerId>,
    /// Murder target once phase 3 has happened. `None` when the demon was executed.
    pub murdered: Option<PlayerId>,
    /// Seats still alive.
    pub alive: PlayerMask,
    /// Current phase.
    pub phase: Phase,
    /// `None` until the play is terminal.
    pub score: Option<f64>,
    /// Whether the infinite tail has been established.
    pub tail_established: bool,
    /// Trailing all-silence stages not yet committed into `transcript`.
    pub silent_run: u32,
}

/// Belief record of one seat after setup or at the end of a play.
///
/// No roster id, no round log, no ballots, and no murder target.
#[derive(Clone, Debug)]
pub struct AgentSnapshot {
    /// This seat.
    pub me: PlayerId,
    /// Private signal. The cell is found by matching this, not by a roster id.
    pub obs: Observation,
    /// Cell of `me` whose observation equals `obs`.
    pub cell: CellId,
    /// Policy level that selects this seat's real actions.
    pub true_level: u32,
    /// Level used to fill `table`. For standard level-k this is `true_level`
    /// saturating at 0, and a level-0 agent attributes level 0. The engine does
    /// not derive one field from the other.
    pub attributes: u32,
    /// Beliefs under `attributes`, not under the other seats' true policies.
    pub table: CellTable,
}

/// A play that established the tail and scored.
///
/// The tail is this variant. It is not an extra transcript entry. An empty
/// `prefix` here is a completed all-silence game.
#[derive(Clone, Debug)]
pub struct CompletedPlay {
    /// Drawn roster.
    pub roster: RosterId,
    /// Stored prefix. Intervening silences included, tail excluded.
    pub prefix: Transcript,
    /// Every collected deliberation stage. See [`Engine::round_log`].
    pub round_log: Vec<Vec<TalkAction>>,
    /// Ballots in [`PlayerId`] order.
    pub votes: Vec<PlayerMask>,
    /// Published execution result.
    pub executed: Option<PlayerId>,
    /// Murder target, or `None` when the demon was executed.
    pub murdered: Option<PlayerId>,
    /// Living set after execution and, when it happened, the murder.
    pub alive: PlayerMask,
    /// Terminal score.
    pub score: f64,
    /// Per-seat utility, in [`PlayerId`] order. Dead seats included.
    pub utilities: Vec<f64>,
    /// One snapshot per seat, in [`PlayerId`] order, after the execution update.
    ///
    /// There is no further update on the score or the murder target.
    pub agents: Vec<AgentSnapshot>,
}

/// A play that hit the stage cap before the tail was established.
///
/// An empty `prefix` here is the cap, including a cap of 0. It is not an
/// all-silence game. That game is a [`CompletedPlay`] with an empty prefix.
#[derive(Clone, Debug)]
pub struct CappedPlay {
    /// Drawn roster.
    pub roster: RosterId,
    /// Prefix committed before the cap. May be empty.
    pub prefix: Transcript,
    /// Trailing silences not committed. Zero when the cap hits before any stage.
    pub silent_run: u32,
    /// Stages collected before the cap, including a trailing silent run.
    pub round_log: Vec<Vec<TalkAction>>,
}

/// Outcome of [`play`]. The stage cap is [`Self::Capped`], not an error.
#[derive(Clone, Debug)]
pub enum Run {
    /// Tail established, then execution, murder if any, and score.
    Completed(CompletedPlay),
    /// Stage cap reached first.
    Capped(CappedPlay),
}

/// A policy return or a seat list that is not a legal play.
///
/// The stage cap is not an error. It is [`Run::Capped`].
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum PlayError {
    /// `action` was not legal for `player`. The living set is left unchanged
    /// because the play record is discarded.
    IllegalTalk {
        /// Seat that returned the action.
        player: PlayerId,
        /// Action that was banned, or otherwise not offered.
        action: TalkAction,
    },
    /// `mask` has a bit at or above `N`.
    IllegalVote {
        /// Seat that returned the mask.
        player: PlayerId,
        /// Mask that was not a subset of the players.
        mask: PlayerMask,
    },
    /// `target` is outside the post-execution living set.
    IllegalMurder {
        /// Demon seat that returned the target.
        player: PlayerId,
        /// Target that was not alive.
        target: PlayerId,
    },
    /// `seats` does not have one entry per player.
    PlayerCountMismatch {
        /// `N` from the game.
        expected: usize,
        /// `seats.len()`.
        got: usize,
    },
    /// `speaker_index` is outside the speakers who submitted a message.
    BadSpeakerIndex {
        /// Index passed to [`resolve_broadcast`].
        speaker_index: usize,
        /// How many players submitted a message.
        speaker_count: usize,
    },
}

/// Why [`setup_agent`] could not match an observation to one cell.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum SetupError {
    /// No cell of `player` has this observation.
    NoMatchingCell {
        /// Seat that was being seated.
        player: PlayerId,
    },
    /// More than one cell of `player` has this observation.
    AmbiguousCell {
        /// Seat that was being seated.
        player: PlayerId,
    },
}

/// True policy, attributed policy, and the two levels stored on the agent.
///
/// `true_policy` is called for this seat's real talk, vote, and murder.
/// `attributed_policy` is what fills this seat's table, including the snapshots
/// of other seats. Passing [`crate::LevelK`] as the snapshot policy nests a search.
/// For a level-k agent the attributed policy is the lower level.
#[derive(Clone, Copy)]
pub struct SeatSpec<'a> {
    /// Selects the real action of this seat.
    pub true_policy: &'a dyn Policy,
    /// Fills this seat's table.
    pub attributed_policy: &'a dyn Policy,
    /// Stored on the snapshot as the true level.
    pub true_level: u32,
    /// Stored on the snapshot as the attributed level.
    pub attributes: u32,
}

/// Draw the public statement of one deliberation stage.
///
/// Speakers are the seats whose action is [`TalkAction::Say`], in ascending
/// [`PlayerId`]. If there are none, the result is [`Statement::Silence`] and
/// `speaker_index` is ignored. Otherwise `speaker_index` indexes that list and
/// the result is [`Statement::Said`] for that seat and the set they submitted.
///
/// Does not check bans and does not draw. The caller checks legality first and
/// draws only when someone spoke. Returns [`PlayError::BadSpeakerIndex`] when
/// someone spoke and the index is out of range.
#[allow(unused_variables)]
pub fn resolve_broadcast(
    submissions: &[TalkAction],
    speaker_index: usize,
) -> Result<Statement, PlayError> {
    todo!("engine::resolve_broadcast")
}

/// Seat an agent from the observation alone.
///
/// Find the unique cell of `me` in `cells.cell_obs` whose observation equals
/// `obs`. Do not take a roster id. The table is [`crate::uniform`] on `cells`.
/// `NoMatchingCell` and `AmbiguousCell` are the two match failures.
#[allow(unused_variables)]
pub fn setup_agent(
    game: &StaticGame,
    cells: &CellPartition,
    me: PlayerId,
    obs: Observation,
    true_level: u32,
    attributes: u32,
) -> Result<AgentSnapshot, SetupError> {
    todo!("engine::setup_agent")
}

/// Run one play.
///
/// # Draws
///
/// The first [`Draw::uniform`] call is `uniform(R)` and indexes
/// [`StaticGame::rosters`]. After that, a round in which someone spoke calls
/// `uniform(speaker_count)` and the value indexes speakers in ascending
/// [`PlayerId`]. All-silence rounds do not draw. An illegal submission returns
/// [`Err`] before the draw. Tail checks and belief updates do not draw.
///
/// # Deliberation
///
/// `stage_cap` is the maximum number of stages that may be collected. `stages_used`
/// starts at 0. When `stages_used == stage_cap` before a stage is collected, the
/// result is [`Ok`]`(`[`Run::Capped`]`)`. A cap of 0 is an empty prefix, `silent_run`
/// 0, and no round-log entries.
///
/// Each collected stage, in seat order, asks `true_policy.talk` on that seat's
/// occupied cell, that seat's table, and the current working view. Append the
/// vector to the round log and increment `stages_used`. If any action fails
/// [`crate::check_talk`], return [`PlayError::IllegalTalk`] and discard the play.
///
/// If anyone spoke, commit `silent_run` as that many [`Statement::Silence`]
/// entries, in order, and apply one ordinary silence update per committed silence
/// on every agent's table, using that agent's `attributed_policy`. Then append the
/// [`Statement::Said`] from [`resolve_broadcast`] and apply one statement update.
/// Reset `silent_run` to 0.
///
/// If everyone was silent, increment `silent_run` and call
/// [`crate::occupied_cells_stay_silent`] on the true policies and the current
/// working view. [`crate::TailCheck::WouldSpeak`] continues the loop.
/// [`crate::TailCheck::Cap`] returns [`Run::Capped`]. [`crate::TailCheck::Established`]
/// drops the trailing run from the stored prefix (the rounds stay in the round
/// log), sets `silent_run` to 0, applies one tail update per agent, and sets the
/// tail flag. It does not also apply those stages as silence updates.
///
/// Belief updates run once per agent, on that agent's table, with that agent's
/// attributed policy. The true policy is not the snapshot policy.
///
/// # Execution, murder, score
///
/// Votes are read from each true policy on the post-tail table and the completed
/// view. A mask with a bit at or above `N` is [`PlayError::IllegalVote`]. Publish
/// only the execution result of those true ballots. Then each agent updates on
/// that result from the ballots implied by their attributed policy. Do not also
/// filter the demon's row by the demon's ballot.
///
/// If the executed player is the demon, clear that living bit, set `murdered` to
/// `None`, score `1`, and stop. There is no murder.
///
/// Otherwise clear the executed bit if someone was executed, then ask the true
/// demon policy to murder from the post-execution table. The legal set still
/// contains the demon. A target outside it is [`PlayError::IllegalMurder`] and
/// does not leave a completed play whose living set ignored the target. Clear the
/// target's bit. If living Evil then strictly outnumbers living Good, the score
/// is `0`. A tie is `1/2`. Otherwise the score is living Good over living players.
/// Utility is the score for Good and `1 - score` for Evil, dead seats included.
///
/// There is no belief update on the score or on the murder target.
///
/// # Seats
///
/// `seats.len()` must equal `N`. Otherwise [`PlayError::PlayerCountMismatch`].
/// `pool` is the play's pool. Policies may intern into it. The function calls
/// [`crate::partition`] on `game` for the cells it uses.
#[allow(unused_variables)]
pub fn play(
    game: &StaticGame,
    pool: &mut SetPool,
    seats: &[SeatSpec<'_>],
    draw: &mut dyn Draw,
    stage_cap: u32,
) -> Result<Run, PlayError> {
    todo!("engine::play")
}

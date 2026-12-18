//! One play. The engine owns the roster, the round log, and the ballots.
//!
//! It does not hand an agent the roster id, another player's submissions, another
//! player's ballot, or the murder target. Bans are derived from the prefix by
//! [`crate::is_banned`]. There is no ban cache on [`Engine`].

use crate::belief::{uniform, update_on_execution, update_on_statement, update_on_tail, CellTable};
use crate::cells::{observation_at, partition, CellPartition, Observation};
use crate::draw::Draw;
use crate::game::StaticGame;
use crate::ids::{CellId, PlayerId, PlayerMask, RosterId};
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::{execution_result, terminal_score, utilities};
use crate::tail::{occupied_cells_stay_silent, TailCheck};
use crate::transcript::{check_talk, Statement, TalkAction, Transcript, WorkingView};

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

/// A stage driver stopped before the play could finish.
///
/// The play does not fill in a silence, an empty ballot, or a murder.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum DriverError {
    /// `player`'s terminal closed.
    Closed {
        /// Seat whose terminal closed.
        player: PlayerId,
    },
}

/// [`PlayError`], or a [`StageDriver`] that stopped.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum DrivenError {
    /// The actions were not a legal play.
    Play(PlayError),
    /// The driver stopped. No action was invented for that seat.
    Driver(DriverError),
}

/// Attributed policy, tail policy, and the levels stored on one driven seat.
///
/// `tail_policy` is what the occupied-cell check calls. It is not the real
/// action. A direct seat passes a silence policy here, and only once that seat
/// has committed. Until then [`StageDriver::blocks_tail`] keeps the check from running.
#[derive(Clone, Copy)]
pub struct DrivenSeat<'a> {
    /// Fills this seat's table.
    pub attributed_policy: &'a dyn Policy,
    /// True policy of a bot, or silence for a committed direct seat.
    pub tail_policy: &'a dyn Policy,
    /// Stored on the snapshot as the true level.
    pub true_level: u32,
    /// Stored on the snapshot as the attributed level.
    pub attributes: u32,
}

/// One seat at talk or at vote.
#[derive(Clone, Copy)]
pub struct SeatTurn<'a> {
    /// Post-update table and the working view.
    pub query: QueryCtx<'a>,
    /// This seat's own submissions, including ones that were not drawn.
    pub own_talk: &'a [TalkAction],
}

/// The demon's murder prompt.
#[derive(Clone, Copy)]
pub struct MurderTurn<'a> {
    /// Post-execution table. `query.me` is the demon.
    pub query: QueryCtx<'a>,
    /// Published execution result. `None` means nobody was executed.
    pub executed: Option<PlayerId>,
    /// Living set after removing `executed`, when `executed` is `Some`.
    pub alive: PlayerMask,
}

/// Real actions for [`play_driven`].
///
/// Belief updates do not call this trait. The occupied-cell tail check does not
/// either: it calls [`DrivenSeat::tail_policy`] unless [`Self::blocks_tail`] says
/// the seat is still willing to speak.
pub trait StageDriver {
    /// One action per seat, in [`PlayerId`] order.
    fn talk(
        &mut self,
        seats: &[SeatTurn<'_>],
        pool: &mut SetPool,
    ) -> Result<Vec<TalkAction>, DriverError>;

    /// `true` while this seat must be asked again before the silent tail can start.
    fn blocks_tail(&self, seat: usize) -> bool;

    /// One ballot per seat, in [`PlayerId`] order.
    fn vote(&mut self, seats: &[SeatTurn<'_>]) -> Result<Vec<PlayerMask>, DriverError>;

    /// The execution is public. Murder has not been chosen yet.
    fn execution(
        &mut self,
        executed: Option<PlayerId>,
        alive: PlayerMask,
    ) -> Result<(), DriverError>;

    /// The demon's target. Called only when the demon was not executed.
    fn murder(&mut self, turn: &MurderTurn<'_>) -> Result<PlayerId, DriverError>;

    /// The play reached a vote or the stage cap.
    fn finished(&mut self, run: &Run);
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
pub fn resolve_broadcast(
    submissions: &[TalkAction],
    speaker_index: usize,
) -> Result<Statement, PlayError> {
    let mut speakers = Vec::new();
    for (index, action) in submissions.iter().enumerate() {
        if let TalkAction::Say(message) = *action {
            speakers.push((PlayerId(index as u16), message));
        }
    }
    if speakers.is_empty() {
        return Ok(Statement::Silence);
    }
    match speakers.get(speaker_index) {
        Some(&(player, message)) => Ok(Statement::Said { player, message }),
        None => Err(PlayError::BadSpeakerIndex {
            speaker_index,
            speaker_count: speakers.len(),
        }),
    }
}

/// Seat an agent from the observation alone.
///
/// Find the unique cell of `me` in `cells.cell_obs` whose observation equals
/// `obs`. Do not take a roster id. The table is [`crate::uniform`] on `cells`.
/// `NoMatchingCell` and `AmbiguousCell` are the two match failures.
pub fn setup_agent(
    game: &StaticGame,
    cells: &CellPartition,
    me: PlayerId,
    obs: Observation,
    true_level: u32,
    attributes: u32,
) -> Result<AgentSnapshot, SetupError> {
    let Some(observations) = cells.cell_obs.get(me.0 as usize) else {
        return Err(SetupError::NoMatchingCell { player: me });
    };
    let mut cell = None;
    for (index, observation) in observations.iter().enumerate() {
        if *observation != obs {
            continue;
        }
        if cell.is_some() {
            return Err(SetupError::AmbiguousCell { player: me });
        }
        cell = Some(CellId(index as u32));
    }
    let Some(cell) = cell else {
        return Err(SetupError::NoMatchingCell { player: me });
    };
    Ok(AgentSnapshot {
        me,
        obs,
        cell,
        true_level,
        attributes,
        table: uniform(game, cells),
    })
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
pub fn play(
    game: &StaticGame,
    pool: &mut SetPool,
    seats: &[SeatSpec<'_>],
    draw: &mut dyn Draw,
    stage_cap: u32,
) -> Result<Run, PlayError> {
    let driven: Vec<DrivenSeat<'_>> = seats
        .iter()
        .map(|seat| DrivenSeat {
            attributed_policy: seat.attributed_policy,
            tail_policy: seat.true_policy,
            true_level: seat.true_level,
            attributes: seat.attributes,
        })
        .collect();
    let mut driver = PolicyDriver { seats };
    match play_driven(game, pool, &driven, &mut driver, draw, stage_cap) {
        Ok(run) => Ok(run),
        Err(DrivenError::Play(error)) => Err(error),
        Err(DrivenError::Driver(_)) => {
            unreachable!("a policy driver does not close a seat")
        }
    }
}

/// One play whose real actions come from `driver`.
///
/// The roster draw, the speaker draw, ban checks, belief updates, the tail
/// check, execution, and the score are the same as [`play`]. `driver` is asked
/// for talk, votes, and the demon's murder. It is not asked on a hypothetical
/// transcript. A seat with [`StageDriver::blocks_tail`] set keeps an all-silence
/// stage from entering the tail check. Otherwise the check calls
/// [`DrivenSeat::tail_policy`].
///
/// `seats.len()` must equal `N`. Otherwise [`PlayError::PlayerCountMismatch`],
/// wrapped in [`DrivenError::Play`].
pub fn play_driven(
    game: &StaticGame,
    pool: &mut SetPool,
    seats: &[DrivenSeat<'_>],
    driver: &mut dyn StageDriver,
    draw: &mut dyn Draw,
    stage_cap: u32,
) -> Result<Run, DrivenError> {
    let player_count = game.rosters[0].0.len();
    if seats.len() != player_count {
        return Err(DrivenError::Play(PlayError::PlayerCountMismatch {
            expected: player_count,
            got: seats.len(),
        }));
    }

    let roster = RosterId(draw.uniform(game.rosters.len()) as u32);
    let cells = partition(game);
    let mut agents = Vec::with_capacity(player_count);
    for (index, seat) in seats.iter().enumerate() {
        let me = PlayerId(index as u16);
        let obs = observation_at(game, me, roster);
        let agent = setup_agent(game, &cells, me, obs, seat.true_level, seat.attributes)
            .expect("dealt observation matches one cell");
        agents.push(agent);
    }

    let attributed: Vec<&dyn Policy> = seats.iter().map(|seat| seat.attributed_policy).collect();

    let mut view = WorkingView::default();
    let mut round_log: Vec<Vec<TalkAction>> = Vec::new();
    let mut stages_used = 0u32;
    let mut silent_run = 0u32;

    loop {
        if stages_used == stage_cap {
            let run = Run::Capped(CappedPlay {
                roster,
                prefix: view.prefix,
                silent_run,
                round_log,
            });
            driver.finished(&run);
            return Ok(run);
        }

        let submissions = {
            let own = own_columns(&round_log, player_count);
            let turns = seat_turns(game, &cells, &agents, &view, &own);
            driver.talk(&turns, pool).map_err(DrivenError::Driver)?
        };
        assert_eq!(
            submissions.len(),
            player_count,
            "stage driver returned the wrong number of talk actions"
        );
        for (index, action) in submissions.iter().copied().enumerate() {
            check_talk(&view.prefix, PlayerId(index as u16), action).map_err(DrivenError::Play)?;
        }

        let speaker_count = submissions
            .iter()
            .filter(|action| matches!(action, TalkAction::Say(_)))
            .count();
        round_log.push(submissions.clone());
        stages_used += 1;

        if speaker_count == 0 {
            silent_run += 1;
            view.silent_run = silent_run;
            let blocked = (0..player_count).any(|seat| driver.blocks_tail(seat));
            if !blocked {
                let occupied: Vec<(PlayerId, CellId)> =
                    agents.iter().map(|agent| (agent.me, agent.cell)).collect();
                let tables: Vec<CellTable> =
                    agents.iter().map(|agent| agent.table.clone()).collect();
                let tail_policies: Vec<&dyn Policy> =
                    seats.iter().map(|seat| seat.tail_policy).collect();
                match occupied_cells_stay_silent(
                    game,
                    &cells,
                    pool,
                    &occupied,
                    &tables,
                    &tail_policies,
                    &attributed,
                    &view,
                    stage_cap,
                    stages_used,
                ) {
                    TailCheck::WouldSpeak => {}
                    TailCheck::Cap => {
                        let run = Run::Capped(CappedPlay {
                            roster,
                            prefix: view.prefix,
                            silent_run,
                            round_log,
                        });
                        driver.finished(&run);
                        return Ok(run);
                    }
                    TailCheck::Established => {
                        // Trailing silences were never stored. One tail update, not one per stage.
                        view.silent_run = 0;
                        for (agent, policy) in agents.iter_mut().zip(attributed.iter()) {
                            update_on_tail(
                                &mut agent.table,
                                game,
                                &cells,
                                pool,
                                *policy,
                                &view,
                                stage_cap,
                                stages_used,
                            );
                        }
                        view.tail_established = true;
                        break;
                    }
                }
            }
        } else {
            let speaker_index = draw.uniform(speaker_count);
            let statement =
                resolve_broadcast(&submissions, speaker_index).map_err(DrivenError::Play)?;
            let pending = silent_run;
            for _ in 0..pending {
                commit_statement(
                    game,
                    &cells,
                    pool,
                    &attributed,
                    &mut agents,
                    &mut view.prefix,
                    Statement::Silence,
                );
            }
            commit_statement(
                game,
                &cells,
                pool,
                &attributed,
                &mut agents,
                &mut view.prefix,
                statement,
            );
            silent_run = 0;
            view.silent_run = 0;
        }
    }

    view.sets = pool.sets().to_vec();
    let ballots = {
        let own = own_columns(&round_log, player_count);
        let turns = seat_turns(game, &cells, &agents, &view, &own);
        driver.vote(&turns).map_err(DrivenError::Driver)?
    };
    assert_eq!(
        ballots.len(),
        player_count,
        "stage driver returned the wrong number of ballots"
    );
    for (index, mask) in ballots.iter().copied().enumerate() {
        if !mask_fits(mask, player_count) {
            return Err(DrivenError::Play(PlayError::IllegalVote {
                player: PlayerId(index as u16),
                mask,
            }));
        }
    }
    let executed = execution_result(&ballots, player_count);
    for (agent, policy) in agents.iter_mut().zip(attributed.iter()) {
        update_on_execution(&mut agent.table, game, &cells, *policy, &view, executed);
    }

    let demon = game.demon_of[roster.0 as usize];
    let mut alive = PlayerMask::full(player_count);
    if let Some(player) = executed {
        alive.remove(player);
    }
    driver
        .execution(executed, alive)
        .map_err(DrivenError::Driver)?;
    let murdered = if executed == Some(demon) {
        None
    } else {
        let demon_index = demon.0 as usize;
        let target = {
            let query = QueryCtx {
                game,
                cells: &cells,
                table: &agents[demon_index].table,
                view: &view,
                me: demon,
                cell: agents[demon_index].cell,
            };
            driver
                .murder(&MurderTurn {
                    query,
                    executed,
                    alive,
                })
                .map_err(DrivenError::Driver)?
        };
        if target.0 as usize >= player_count || !alive.contains(target) {
            return Err(DrivenError::Play(PlayError::IllegalMurder {
                player: demon,
                target,
            }));
        }
        alive.remove(target);
        Some(target)
    };
    let score = terminal_score(game, roster, executed, murdered)
        .expect("execution and murder are a legal terminal pair");

    let run = Run::Completed(CompletedPlay {
        roster,
        prefix: view.prefix,
        round_log,
        votes: ballots,
        executed,
        murdered,
        alive,
        score,
        utilities: utilities(game, roster, score),
        agents,
    });
    driver.finished(&run);
    Ok(run)
}

/// Answers every stage from [`SeatSpec::true_policy`] and never blocks the tail.
struct PolicyDriver<'a> {
    seats: &'a [SeatSpec<'a>],
}

impl StageDriver for PolicyDriver<'_> {
    fn talk(
        &mut self,
        seats: &[SeatTurn<'_>],
        pool: &mut SetPool,
    ) -> Result<Vec<TalkAction>, DriverError> {
        Ok(seats
            .iter()
            .enumerate()
            .map(|(index, turn)| self.seats[index].true_policy.talk(&turn.query, pool))
            .collect())
    }

    fn blocks_tail(&self, _seat: usize) -> bool {
        false
    }

    fn vote(&mut self, seats: &[SeatTurn<'_>]) -> Result<Vec<PlayerMask>, DriverError> {
        Ok(seats
            .iter()
            .enumerate()
            .map(|(index, turn)| self.seats[index].true_policy.vote(&turn.query))
            .collect())
    }

    fn execution(
        &mut self,
        _executed: Option<PlayerId>,
        _alive: PlayerMask,
    ) -> Result<(), DriverError> {
        Ok(())
    }

    fn murder(&mut self, turn: &MurderTurn<'_>) -> Result<PlayerId, DriverError> {
        let index = turn.query.me.0 as usize;
        Ok(self.seats[index].true_policy.murder(&MurderCtx {
            query: turn.query,
            executed: turn.executed,
            alive: turn.alive,
        }))
    }

    fn finished(&mut self, _run: &Run) {}
}

/// Ordinary prefix update on every agent's table, then append `statement`.
///
/// `silent_run` is 0 here. Committed silences are prefix entries, which is how
/// [`crate::replay`] rebuilds the table.
fn commit_statement(
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    attributed: &[&dyn Policy],
    agents: &mut [AgentSnapshot],
    prefix: &mut Transcript,
    statement: Statement,
) {
    let view = WorkingView {
        prefix: prefix.clone(),
        silent_run: 0,
        tail_established: false,
        sets: Vec::new(),
    };
    for (agent, policy) in agents.iter_mut().zip(attributed) {
        update_on_statement(
            &mut agent.table,
            game,
            cells,
            pool,
            *policy,
            &view,
            &statement,
        );
    }
    prefix.0.push(statement);
}

/// Each seat's submissions, in stage order.
fn own_columns(round_log: &[Vec<TalkAction>], player_count: usize) -> Vec<Vec<TalkAction>> {
    (0..player_count)
        .map(|seat| round_log.iter().map(|stage| stage[seat]).collect())
        .collect()
}

fn seat_turns<'a>(
    game: &'a StaticGame,
    cells: &'a CellPartition,
    agents: &'a [AgentSnapshot],
    view: &'a WorkingView,
    own: &'a [Vec<TalkAction>],
) -> Vec<SeatTurn<'a>> {
    agents
        .iter()
        .enumerate()
        .map(|(index, agent)| SeatTurn {
            query: QueryCtx {
                game,
                cells,
                table: &agent.table,
                view,
                me: agent.me,
                cell: agent.cell,
            },
            own_talk: &own[index],
        })
        .collect()
}

/// Whether every set bit of `mask` names a player in `0..player_count`.
fn mask_fits(mask: PlayerMask, player_count: usize) -> bool {
    if player_count >= 64 {
        true
    } else {
        mask.0 >> player_count == 0
    }
}

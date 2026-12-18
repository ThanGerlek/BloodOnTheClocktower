//! Log-weight beliefs. `C` and the credence queries read this table. `K` does not.
//!
//! Storage is player-major: index `player * R + roster`. A dropped roster stores
//! [`f64::NEG_INFINITY`], not a finite weight plus `ln(0)`. Outside a cell the
//! weight is 0 and stays 0. [`CellTable::from_weights`] does not renormalize.
//! Updates do, inside each cell, in log space.

use crate::bitset::BitSet;
use crate::cells::CellPartition;
use crate::game::StaticGame;
use crate::ids::{CellId, PlayerId, PlayerMask, RosterId};
use crate::policy::{Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::execution_result;
use crate::transcript::{Statement, TalkAction, Transcript, WorkingView};

/// One agent's beliefs for every cell, under one attributed strategy.
///
/// The table is not shared across agents when those agents attribute different
/// strategies. [`from_weights`](Self::from_weights) records no model failures and
/// leaves each player's failure flags empty until [`uniform`] or an update sizes
/// them to that player's cell count.
#[derive(Clone, Debug)]
pub struct CellTable {
    log_weights: Vec<f64>,
    player_count: usize,
    roster_count: usize,
    /// `failed[player][cell]` once sized. Empty inner vectors mean "not sized".
    failed: Vec<Vec<bool>>,
}

/// A cell whose support was emptied by an update and then restored.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct ModelFailure {
    /// Player whose cell was restored.
    pub player: PlayerId,
    /// Cell that was restored.
    pub cell: CellId,
}

/// How far [`replay`] carries the table.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum ReplayTo {
    /// Uniform initialization, each prefix statement, then one tail update.
    AfterTail,
    /// [`Self::AfterTail`], then the execution update for this public result.
    AfterExecution {
        /// Published execution result.
        executed: Option<PlayerId>,
    },
}

impl CellTable {
    /// Store `ln(weight)` for each positive weight and [`f64::NEG_INFINITY`] for each 0.
    ///
    /// `weights[player][roster]` is the caller's probability, including zeros
    /// outside the relevant cell. This does not renormalize and does not mark a
    /// model failure.
    ///
    /// Panics if the rows have different lengths, or if a weight is negative or
    /// non-finite.
    pub fn from_weights(weights: &[Vec<f64>]) -> Self {
        let player_count = weights.len();
        let roster_count = weights.first().map(Vec::len).unwrap_or(0);
        for (player, row) in weights.iter().enumerate() {
            assert_eq!(
                row.len(),
                roster_count,
                "weight row {player} has length {}, expected {roster_count}",
                row.len()
            );
            for (roster, weight) in row.iter().copied().enumerate() {
                assert!(
                    weight.is_finite() && weight >= 0.0,
                    "weight at player {player} roster {roster} must be finite and non-negative, got {weight}"
                );
            }
        }
        let mut log_weights = Vec::with_capacity(player_count * roster_count);
        for row in weights {
            for weight in row.iter().copied() {
                if weight > 0.0 {
                    log_weights.push(weight.ln());
                } else {
                    log_weights.push(f64::NEG_INFINITY);
                }
            }
        }
        CellTable {
            log_weights,
            player_count,
            roster_count,
            failed: vec![Vec::new(); player_count],
        }
    }

    /// Number of player rows.
    pub fn player_count(&self) -> usize {
        self.player_count
    }

    /// Number of roster columns.
    pub fn roster_count(&self) -> usize {
        self.roster_count
    }

    /// Log-weight of `roster` in `player`'s row.
    ///
    /// [`f64::NEG_INFINITY`] when the roster was dropped or is outside the cell.
    /// Index is `player * roster_count + roster`.
    pub fn log_weight(&self, player: PlayerId, roster: RosterId) -> f64 {
        self.log_weights[self.index(player, roster)]
    }

    /// Probability of `roster` in `player`'s row.
    ///
    /// Zero when the log-weight is [`f64::NEG_INFINITY`].
    pub fn weight(&self, player: PlayerId, roster: RosterId) -> f64 {
        let log_weight = self.log_weight(player, roster);
        if log_weight.is_finite() {
            log_weight.exp()
        } else {
            0.0
        }
    }

    fn index(&self, player: PlayerId, roster: RosterId) -> usize {
        let player = player.0 as usize;
        let roster = roster.0 as usize;
        assert!(
            player < self.player_count,
            "player {} is outside 0..{}",
            player,
            self.player_count
        );
        assert!(
            roster < self.roster_count,
            "roster {roster} is outside 0..{}",
            self.roster_count
        );
        player * self.roster_count + roster
    }

    /// Whether an update emptied this cell and the previous weights were restored.
    pub fn model_failed(&self, player: PlayerId, cell: CellId) -> bool {
        self.failed
            .get(player.0 as usize)
            .and_then(|flags| flags.get(cell.0 as usize))
            .copied()
            .unwrap_or(false)
    }

    fn ensure_failure_flags(&mut self, cells: &CellPartition) {
        if self.failed.len() < self.player_count {
            self.failed.resize(self.player_count, Vec::new());
        }
        for player in 0..self.player_count {
            let cell_count = cells.members.get(player).map(Vec::len).unwrap_or(0);
            if self.failed[player].len() < cell_count {
                self.failed[player].resize(cell_count, false);
            }
        }
    }

    /// Rosters in `cell` whose weight is strictly positive.
    ///
    /// This is the set `C` reads. It is not [`crate::CellPartition::members`].
    /// The result has width `roster_count`, with high bits clear.
    pub fn positive_support(
        &self,
        cells: &CellPartition,
        player: PlayerId,
        cell: CellId,
    ) -> BitSet {
        let members = &cells.members[player.0 as usize][cell.0 as usize];
        let ids = members
            .iter()
            .filter(|roster| self.weight(player, *roster) > 0.0);
        BitSet::from_ids(self.roster_count, ids)
    }
}

/// Uniform table: on each cell, weight `1 / |cell|` on its members and 0 elsewhere.
///
/// Log-weights are `ln` of those values. Failure flags are sized and all false.
/// The empty transcript depends only on public data.
pub fn uniform(game: &StaticGame, cells: &CellPartition) -> CellTable {
    let player_count = cells.members.len();
    let roster_count = cells
        .cell_id
        .first()
        .map(Vec::len)
        .unwrap_or(game.rosters.len());
    let mut log_weights = vec![f64::NEG_INFINITY; player_count.saturating_mul(roster_count)];
    let mut failed = Vec::with_capacity(player_count);
    for (player, player_cells) in cells.members.iter().enumerate() {
        failed.push(vec![false; player_cells.len()]);
        for members in player_cells {
            let size = members.count();
            if size == 0 {
                continue;
            }
            let log_weight = (size as f64).recip().ln();
            for roster in members.iter() {
                let slot = player * roster_count + roster.0 as usize;
                log_weights[slot] = log_weight;
            }
        }
    }
    CellTable {
        log_weights,
        player_count,
        roster_count,
        failed,
    }
}

/// Whether player `player` is certain of `phi` at `roster` under this table.
///
/// True when the positive support of that player's cell at `roster` is a subset
/// of `phi`. Does not read cell membership as the knowledge set, and does not
/// treat a zero-weight roster as possible.
pub fn certain(
    table: &CellTable,
    cells: &CellPartition,
    player: PlayerId,
    roster: RosterId,
    phi: &BitSet,
) -> bool {
    let cell = cells.cell_id[player.0 as usize][roster.0 as usize];
    table.positive_support(cells, player, cell).is_subset(phi)
}

/// Rosters at which [`certain`] holds.
///
/// Recomputed from `table`. The result has the same width as `phi`, with high
/// bits clear.
pub fn certain_extension(
    table: &CellTable,
    cells: &CellPartition,
    player: PlayerId,
    phi: &BitSet,
) -> BitSet {
    let width = phi.roster_count();
    let rosters = (0..width).filter_map(|index| {
        let roster = RosterId(index as u32);
        certain(table, cells, player, roster, phi).then_some(roster)
    });
    BitSet::from_ids(width, rosters)
}

/// Weight that `player`'s `cell` assigns to `phi`.
///
/// Sum of weights on rosters in `phi`. Weights outside the cell are zero.
pub fn credence(
    table: &CellTable,
    cells: &CellPartition,
    player: PlayerId,
    cell: CellId,
    phi: &BitSet,
) -> f64 {
    let members = &cells.members[player.0 as usize][cell.0 as usize];
    let mut sum = 0.0;
    for roster in phi.iter() {
        if members.contains(roster) {
            sum += table.weight(player, roster);
        }
    }
    sum
}

/// `me`'s expected value of `other`'s credence in `phi`.
///
/// Sum over rosters `k` in `me`'s cell of `me`'s weight at `k` times `other`'s
/// credence in `phi` on `other`'s cell at `k`.
pub fn expected_credence(
    table: &CellTable,
    cells: &CellPartition,
    me: PlayerId,
    my_cell: CellId,
    other: PlayerId,
    phi: &BitSet,
) -> f64 {
    let members = &cells.members[me.0 as usize][my_cell.0 as usize];
    let mut sum = 0.0;
    for roster in members.iter() {
        let weight = table.weight(me, roster);
        if weight == 0.0 {
            continue;
        }
        let other_cell = cells.cell_id[other.0 as usize][roster.0 as usize];
        sum += weight * credence(table, cells, other, other_cell, phi);
    }
    sum
}

/// Apply one committed prefix statement.
///
/// Snapshot every cell's talk action from `attributed` before any weight changes.
/// Query order is ascending [`PlayerId`], and within a player ascending [`CellId`],
/// so newly interned ids are deterministic. The snapshot uses `view` as it stands
/// before `statement` is appended.
///
/// For roster `k`, let `S(k)` be the seats whose snapshotted action is `Say`. The
/// cell being updated contributes its own snapshotted action.
///
/// - [`Statement::Silence`], and `S(k)` empty: add 0 to the log-weight.
/// - [`Statement::Said`], and the drawn speaker's snapshotted action is `Say` of
///   that set: add `ln(1 / |S(k)|)`.
/// - Otherwise set the log-weight to [`f64::NEG_INFINITY`].
///
/// Do not add `ln(0)` to a finite weight. Do not substitute likelihood 1 for
/// `1 / |S(k)|`. Do not update only the speaker's cell. Then renormalize the
/// survivors inside each cell in log space. If every member of a cell is
/// [`f64::NEG_INFINITY`], restore that cell's pre-statement log-weights, mark
/// [`CellTable::model_failed`], and include it in the returned list. `members`
/// does not shrink.
pub fn update_on_statement(
    table: &mut CellTable,
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    attributed: &dyn Policy,
    view: &WorkingView,
    statement: &Statement,
) -> Vec<ModelFailure> {
    let actions = snapshot_talk(game, cells, table, view, pool, attributed);
    let log_likelihood: Vec<f64> = (0..table.roster_count)
        .map(|roster| statement_log_likelihood(&actions, cells, roster, statement))
        .collect();
    apply_log_likelihoods(table, cells, &log_likelihood)
}

/// Apply the infinite silent tail as one update, not as one silence per stage.
///
/// `view` is the stored prefix with the trailing run already dropped
/// (`silent_run == 0`, `tail_established == false`). At roster `k` the likelihood
/// is 1 when `attributed` stays silent on every longer silent extension of that
/// prefix, and 0 when some extension would broadcast. Likelihood 0 sets the
/// log-weight to [`f64::NEG_INFINITY`]. A roster that is silent on the next stage
/// and speaks on a later one is likelihood 0. One ordinary silence update would
/// leave it in place. That zero is this function doing its job.
///
/// The walk that decides the per-roster likelihood is bounded by `stage_cap` and
/// `stages_used`, and it quantifies over rosters. It is not
/// [`crate::occupied_cells_stay_silent`], which only looks at occupied cells.
/// Hypothetical updates inside the walk are not committed. Snapshot order matches
/// [`update_on_statement`]. The same restore-and-mark rule applies when a cell's
/// support is emptied.
pub fn update_on_tail(
    table: &mut CellTable,
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    attributed: &dyn Policy,
    view: &WorkingView,
    stage_cap: u32,
    stages_used: u32,
) -> Vec<ModelFailure> {
    let survives = tail_survives(
        table,
        game,
        cells,
        pool,
        attributed,
        view,
        stage_cap,
        stages_used,
    );
    let log_likelihood: Vec<f64> = survives
        .into_iter()
        .map(|alive| if alive { 0.0 } else { f64::NEG_INFINITY })
        .collect();
    apply_log_likelihoods(table, cells, &log_likelihood)
}

/// Reweight by the published execution result.
///
/// Snapshot ballots from `attributed` on the post-tail table before weights move.
/// `view.tail_established` is set, so the vote reads the completed transcript.
/// Likelihood is 1 where those ballots produce `executed`, and 0 otherwise.
/// Several ballot vectors can share one result and stay in one public cell. Do
/// not also filter the demon's row by the ballot the demon cast. The same
/// restore-and-mark rule applies when a cell's support is emptied.
pub fn update_on_execution(
    table: &mut CellTable,
    game: &StaticGame,
    cells: &CellPartition,
    attributed: &dyn Policy,
    view: &WorkingView,
    executed: Option<PlayerId>,
) -> Vec<ModelFailure> {
    let votes = snapshot_votes(game, cells, table, view, attributed);
    let player_count = votes.len();
    let log_likelihood: Vec<f64> = (0..table.roster_count)
        .map(|roster| {
            let ballots: Vec<PlayerMask> = (0..player_count)
                .map(|player| {
                    let cell = cells.cell_id[player][roster];
                    votes[player][cell.0 as usize]
                })
                .collect();
            if execution_result(&ballots, player_count) == executed {
                0.0
            } else {
                f64::NEG_INFINITY
            }
        })
        .collect();
    apply_log_likelihoods(table, cells, &log_likelihood)
}

/// Rebuild a table from the stored prefix and the attributed policy.
///
/// Start from [`uniform`]. Apply [`update_on_statement`] to each prefix entry in
/// order. Those silences are ordinary silence updates. Then apply one
/// [`update_on_tail`]. `stages_used` is the number of deliberation rounds the
/// live play had collected when it entered the tail, which is `round_log.len()`
/// on the play record and can exceed `prefix`'s length. [`ReplayTo::AfterExecution`]
/// then applies [`update_on_execution`]. There is no update on the score and none
/// on the murder target.
pub fn replay(
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    attributed: &dyn Policy,
    prefix: &Transcript,
    through: ReplayTo,
    stage_cap: u32,
    stages_used: u32,
) -> CellTable {
    let mut table = uniform(game, cells);
    let mut view = WorkingView::default();
    for statement in &prefix.0 {
        update_on_statement(&mut table, game, cells, pool, attributed, &view, statement);
        view.prefix.0.push(*statement);
    }
    update_on_tail(
        &mut table,
        game,
        cells,
        pool,
        attributed,
        &view,
        stage_cap,
        stages_used,
    );
    if let ReplayTo::AfterExecution { executed } = through {
        view.silent_run = 0;
        view.tail_established = true;
        view.sets = pool.sets().to_vec();
        update_on_execution(&mut table, game, cells, attributed, &view, executed);
    }
    table
}

fn snapshot_talk(
    game: &StaticGame,
    cells: &CellPartition,
    table: &CellTable,
    view: &WorkingView,
    pool: &mut SetPool,
    attributed: &dyn Policy,
) -> Vec<Vec<TalkAction>> {
    let mut actions = Vec::with_capacity(cells.members.len());
    for (player_index, player_cells) in cells.members.iter().enumerate() {
        let me = PlayerId(player_index as u16);
        let mut row = Vec::with_capacity(player_cells.len());
        for cell_index in 0..player_cells.len() {
            let ctx = QueryCtx {
                game,
                cells,
                table,
                view,
                me,
                cell: CellId(cell_index as u32),
            };
            row.push(attributed.talk(&ctx, pool));
        }
        actions.push(row);
    }
    actions
}

fn snapshot_votes(
    game: &StaticGame,
    cells: &CellPartition,
    table: &CellTable,
    view: &WorkingView,
    attributed: &dyn Policy,
) -> Vec<Vec<PlayerMask>> {
    let mut votes = Vec::with_capacity(cells.members.len());
    for (player_index, player_cells) in cells.members.iter().enumerate() {
        let me = PlayerId(player_index as u16);
        let mut row = Vec::with_capacity(player_cells.len());
        for cell_index in 0..player_cells.len() {
            let ctx = QueryCtx {
                game,
                cells,
                table,
                view,
                me,
                cell: CellId(cell_index as u32),
            };
            row.push(attributed.vote(&ctx));
        }
        votes.push(row);
    }
    votes
}

fn action_at<'a>(
    actions: &'a [Vec<TalkAction>],
    cells: &CellPartition,
    player: usize,
    roster: usize,
) -> TalkAction {
    let cell = cells.cell_id[player][roster];
    actions[player][cell.0 as usize]
}

fn statement_log_likelihood(
    actions: &[Vec<TalkAction>],
    cells: &CellPartition,
    roster: usize,
    statement: &Statement,
) -> f64 {
    let mut speaker_count = 0usize;
    for player in 0..actions.len() {
        if matches!(
            action_at(actions, cells, player, roster),
            TalkAction::Say(_)
        ) {
            speaker_count += 1;
        }
    }
    match *statement {
        Statement::Silence => {
            if speaker_count == 0 {
                0.0
            } else {
                f64::NEG_INFINITY
            }
        }
        Statement::Said { player, message } => {
            let speaker = player.0 as usize;
            if speaker >= actions.len() {
                return f64::NEG_INFINITY;
            }
            match action_at(actions, cells, speaker, roster) {
                TalkAction::Say(said) if said == message && speaker_count > 0 => {
                    (speaker_count as f64).recip().ln()
                }
                _ => f64::NEG_INFINITY,
            }
        }
    }
}

fn roster_would_speak(actions: &[Vec<TalkAction>], cells: &CellPartition, roster: usize) -> bool {
    (0..actions.len()).any(|player| {
        matches!(
            action_at(actions, cells, player, roster),
            TalkAction::Say(_)
        )
    })
}

/// Depth `d` (1 = the next stage, decided on `view` as passed) is inside the cap
/// when `stages_used + d <= stage_cap`. A roster survives only when no extension
/// inside that cap would broadcast. The silence updates land on a clone.
fn tail_survives(
    table: &CellTable,
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    attributed: &dyn Policy,
    view: &WorkingView,
    stage_cap: u32,
    stages_used: u32,
) -> Vec<bool> {
    let mut hyp = table.clone();
    let mut hyp_view = view.clone();
    let mut survives = vec![true; table.roster_count];
    let mut depth = 1u32;
    loop {
        if u64::from(stages_used) + u64::from(depth) > u64::from(stage_cap) {
            break;
        }
        let actions = snapshot_talk(game, cells, &hyp, &hyp_view, pool, attributed);
        for roster in 0..table.roster_count {
            if roster_would_speak(&actions, cells, roster) {
                survives[roster] = false;
            }
        }
        if survives.iter().all(|alive| !*alive) {
            break;
        }
        update_on_statement(
            &mut hyp,
            game,
            cells,
            pool,
            attributed,
            &hyp_view,
            &Statement::Silence,
        );
        if depth == u32::MAX {
            break;
        }
        hyp_view.silent_run = hyp_view.silent_run.saturating_add(1);
        depth += 1;
    }
    survives
}

fn apply_log_likelihoods(
    table: &mut CellTable,
    cells: &CellPartition,
    log_likelihood: &[f64],
) -> Vec<ModelFailure> {
    assert_eq!(
        log_likelihood.len(),
        table.roster_count,
        "log-likelihood length {}, roster count {}",
        log_likelihood.len(),
        table.roster_count
    );
    table.ensure_failure_flags(cells);
    let prior = table.log_weights.clone();
    let players = table.player_count;
    let rosters = table.roster_count;
    for player in 0..players {
        for roster in 0..rosters {
            let slot = player * rosters + roster;
            table.log_weights[slot] = combine_log(prior[slot], log_likelihood[roster]);
        }
    }
    let mut failures = Vec::new();
    let cell_players = players.min(cells.members.len());
    for player in 0..cell_players {
        for (cell, members) in cells.members[player].iter().enumerate() {
            if !restore_if_emptied(table, &prior, player, members) {
                continue;
            }
            table.failed[player][cell] = true;
            failures.push(ModelFailure {
                player: PlayerId(player as u16),
                cell: CellId(cell as u32),
            });
        }
    }
    failures
}

/// Likelihood 0 assigns [`f64::NEG_INFINITY`] instead of adding `ln(0)`.
fn combine_log(log_weight: f64, log_likelihood: f64) -> f64 {
    if log_weight.is_finite() && log_likelihood.is_finite() {
        log_weight + log_likelihood
    } else {
        f64::NEG_INFINITY
    }
}

/// Renormalize finite members in log space. Returns whether the cell was emptied
/// and its pre-update log-weights were restored.
fn restore_if_emptied(
    table: &mut CellTable,
    prior: &[f64],
    player: usize,
    members: &BitSet,
) -> bool {
    let rosters = table.roster_count;
    let mut finite = Vec::new();
    let mut any_member = false;
    for roster in members.iter() {
        any_member = true;
        let slot = player * rosters + roster.0 as usize;
        if table.log_weights[slot].is_finite() {
            finite.push(slot);
        }
    }
    if !any_member {
        return false;
    }
    if finite.is_empty() {
        for roster in members.iter() {
            let slot = player * rosters + roster.0 as usize;
            table.log_weights[slot] = prior[slot];
        }
        return true;
    }
    let logs: Vec<f64> = finite.iter().map(|&slot| table.log_weights[slot]).collect();
    let normalizer = log_sum_exp(&logs);
    for slot in finite {
        table.log_weights[slot] -= normalizer;
    }
    false
}

fn log_sum_exp(logs: &[f64]) -> f64 {
    let max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let sum = logs.iter().map(|log| (log - max).exp()).sum::<f64>();
    max + sum.ln()
}

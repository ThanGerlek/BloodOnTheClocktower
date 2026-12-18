//! Occupied-cell check for entering the silent tail.
//!
//! This is not the per-roster tail likelihood. The true play stops when the
//! policies of the occupied cells return silence on every longer silent extension
//! of the working view. It does not quantify over counterfactual rosters. A
//! counterfactual roster whose tail likelihood is 0 does not block entry. The
//! tail update then zeros that roster.

use crate::belief::{update_on_statement, CellTable};
use crate::cells::CellPartition;
use crate::game::StaticGame;
use crate::ids::{CellId, PlayerId};
use crate::policy::{Policy, QueryCtx};
use crate::pool::SetPool;
use crate::transcript::{Statement, TalkAction, WorkingView};

/// Result of looking forward from the current working view.
///
/// A `bool` cannot tell "someone would still speak, so keep playing" from "the
/// stage cap cut off the proof". Those are different engine outcomes.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TailCheck {
    /// Every occupied true policy stays silent on every longer extension.
    Established,
    /// Some extension that still fits in the stage cap would broadcast.
    WouldSpeak,
    /// The cap cut off the lookahead before either fact was shown.
    Cap,
}

/// Look forward from `view` along the occupied cells only.
///
/// `occupied`, `tables`, `true_policies`, and `attributed` are parallel, in
/// [`PlayerId`] order, and each has length `N`. `occupied[i]` is the cell player
/// `i` actually occupies. `tables[i]` is that player's table.
///
/// Clone the tables. Query `true_policies` on the occupied cells. After each
/// hypothetical silence, update the clones with `attributed` (one ordinary silence
/// update) and query the true policies again. Table-dependent policies are
/// re-evaluated after those updates. "Ignores silent-run length" does not by
/// itself establish the tail. Do not commit the clones. Do not draw. Do not read
/// a counterfactual roster's policy except as the attributed update already does
/// inside a silence update.
///
/// `stages_used` is how many deliberation stages the true play has already
/// collected. A hypothetical extension at depth `d` (1 = the next stage) is
/// inside the cap when `stages_used + d <= stage_cap`. Depth beyond that yields
/// [`TailCheck::Cap`] if no broadcast was found and silence is not yet proved.
/// Hypothetical depth does not increment the true play's stage counter.
///
/// [`TailCheck::WouldSpeak`] means the caller keeps playing.
/// [`TailCheck::Established`] means the caller drops `view.silent_run` from the
/// stored transcript and applies one tail update, not one silence update per
/// dropped stage. [`TailCheck::Cap`] means the play has not completed.
pub fn occupied_cells_stay_silent(
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    occupied: &[(PlayerId, CellId)],
    tables: &[CellTable],
    true_policies: &[&dyn Policy],
    attributed: &[&dyn Policy],
    view: &WorkingView,
    stage_cap: u32,
    stages_used: u32,
) -> TailCheck {
    let mut tables = tables.to_vec();
    let mut extension = view.clone();
    let base_run = view.silent_run;
    let mut depth = 0u32;

    loop {
        depth = match depth.checked_add(1) {
            Some(depth) => depth,
            None => return TailCheck::Cap,
        };
        // Depth 1 is the next stage and still sees `view.silent_run`. The
        // engine has already counted the silence it just collected.
        if stages_used
            .checked_add(depth)
            .map(|used| used > stage_cap)
            .unwrap_or(true)
        {
            return TailCheck::Cap;
        }
        extension.silent_run = base_run.saturating_add(depth - 1);

        if occupied_broadcasts(
            game,
            cells,
            pool,
            occupied,
            &tables,
            true_policies,
            &extension,
        ) {
            return TailCheck::WouldSpeak;
        }

        for index in 0..occupied.len() {
            let _ = update_on_statement(
                &mut tables[index],
                game,
                cells,
                pool,
                attributed[index],
                &extension,
                &Statement::Silence,
            );
        }

        if occupied_broadcasts(
            game,
            cells,
            pool,
            occupied,
            &tables,
            true_policies,
            &extension,
        ) {
            return TailCheck::WouldSpeak;
        }

        // One silent extension is not proof while a longer run would still
        // broadcast. It is proof when the occupied policies stay silent on
        // every longer run as well, which is immediate when the action does
        // not depend on the run.
        if silent_on_longer_runs(
            game,
            cells,
            pool,
            occupied,
            &tables,
            true_policies,
            view,
            base_run,
            extension.silent_run,
            stage_cap,
            stages_used,
        ) {
            return TailCheck::Established;
        }
    }
}

fn occupied_broadcasts(
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    occupied: &[(PlayerId, CellId)],
    tables: &[CellTable],
    policies: &[&dyn Policy],
    view: &WorkingView,
) -> bool {
    let mut spoke = false;
    for (index, &(me, cell)) in occupied.iter().enumerate() {
        let ctx = QueryCtx {
            game,
            cells,
            table: &tables[index],
            view,
            me,
            cell,
        };
        if !matches!(policies[index].talk(&ctx, pool), TalkAction::Silence) {
            spoke = true;
        }
    }
    spoke
}

/// Extra runs past the last in-cap extension.
///
/// A threshold `silent_run >= T` speaks at [`u32::MAX`]. A policy that speaks
/// on one finite run and is silent at that max — a script indexed by the run —
/// is visible when that run sits in the cap or within this margin.
const PAST_CAP: u32 = 64;

/// Largest window of run lengths scanned one by one. Wider caps spot-check.
const FULL_SCAN: u32 = 8192;

fn silent_on_longer_runs(
    game: &StaticGame,
    cells: &CellPartition,
    pool: &SetPool,
    occupied: &[(PlayerId, CellId)],
    tables: &[CellTable],
    policies: &[&dyn Policy],
    view: &WorkingView,
    base_run: u32,
    current_run: u32,
    stage_cap: u32,
    stages_used: u32,
) -> bool {
    let mut probe_pool = pool.clone();
    let mut probe = view.clone();
    let speaks_at = |run: u32, probe_pool: &mut SetPool, probe: &mut WorkingView| {
        probe.silent_run = run;
        occupied_broadcasts(game, cells, probe_pool, occupied, tables, policies, probe)
    };

    if speaks_at(u32::MAX, &mut probe_pool, &mut probe) {
        return false;
    }

    let max_depth = match stage_cap.checked_sub(stages_used) {
        Some(depth) if depth > 0 => depth,
        _ => return true,
    };
    let last_run = base_run.saturating_add(max_depth - 1);
    let start = current_run.saturating_add(1);
    let end = last_run.saturating_add(PAST_CAP);
    if start > end {
        return true;
    }

    let span = end - start;
    if span > FULL_SCAN {
        return !speaks_at(last_run, &mut probe_pool, &mut probe)
            && !speaks_at(end, &mut probe_pool, &mut probe);
    }

    let mut run = start;
    loop {
        if speaks_at(run, &mut probe_pool, &mut probe) {
            return false;
        }
        if run == end {
            return true;
        }
        run += 1;
    }
}

//! Occupied-cell check for entering the silent tail.
//!
//! This is not the per-roster tail likelihood. The true play stops when the
//! policies of the occupied cells return silence on every longer silent extension
//! of the working view. It does not quantify over counterfactual rosters. A
//! counterfactual roster whose tail likelihood is 0 does not block entry. The
//! tail update then zeros that roster.

use crate::belief::CellTable;
use crate::cells::CellPartition;
use crate::game::StaticGame;
use crate::ids::{CellId, PlayerId};
use crate::policy::Policy;
use crate::pool::SetPool;
use crate::transcript::WorkingView;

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
#[allow(unused_variables)]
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
    todo!("tail::occupied_cells_stay_silent")
}

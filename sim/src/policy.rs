//! What a pure policy is allowed to see, and the trait the engine calls.
//!
//! Talk and vote receive a [`QueryCtx`] and nothing else. The context has no
//! roster id, no round log, no ballots, and no murder target. A pure policy
//! recovers its own past submissions and, for the demon, its own ballot by being
//! called again on the same cell. That reduction holds because shipped policies
//! are pure functions of the cell table. A policy that takes the private log as
//! an extra argument is out of this crate.
//!
//! Murder receives the same context plus the published execution result and the
//! living set after that removal. The demon's own ballot is not a field.

use crate::belief::CellTable;
use crate::cells::CellPartition;
use crate::game::StaticGame;
use crate::ids::PlayerMask;
use crate::ids::{CellId, PlayerId};
use crate::pool::SetPool;
use crate::transcript::{TalkAction, WorkingView};

/// Inputs of talk and vote, and the part of murder that is not the execution result.
#[derive(Clone, Copy)]
pub struct QueryCtx<'a> {
    /// Public rules and roster table.
    pub game: &'a StaticGame,
    /// Hard-knowledge partition. Not changed by messages.
    pub cells: &'a CellPartition,
    /// Beliefs under the model that filled this table.
    pub table: &'a CellTable,
    /// Working deliberation view, including the current silent run.
    pub view: &'a WorkingView,
    /// Seat being queried. On a counterfactual row this is that seat, not the true speaker.
    pub me: PlayerId,
    /// Cell being queried. On a counterfactual row this is that cell, not the true cell.
    pub cell: CellId,
}

/// Inputs of the murder decision.
#[derive(Clone, Copy)]
pub struct MurderCtx<'a> {
    /// Post-execution table and the completed transcript (`tail_established` is set).
    pub query: QueryCtx<'a>,
    /// Published execution result. `None` means nobody was executed. It is not seat 0.
    pub executed: Option<PlayerId>,
    /// Living set after removing `executed`, when `executed` is `Some`.
    ///
    /// The demon is still in this set. A target outside it is an illegal return.
    pub alive: PlayerMask,
}

/// Pure action function of `(table, transcript, me, cell)` plus the public game.
///
/// The engine calls the true policy only for the occupied cell's real submission,
/// vote, and murder. Belief updates call the attributed policy on every cell,
/// including counterfactual rows. Implementations must not read anything that is
/// not on the context they are given.
pub trait Policy {
    /// Deliberation action for the queried cell.
    ///
    /// May intern into `pool`. Silence is always legal. A [`crate::SetId`] already
    /// broadcast by `ctx.me` is not.
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction;

    /// Approval ballot for the queried cell.
    ///
    /// Any subset of the players is legal, including empty, `{me}`, and everyone.
    /// Bits at or above `N` are illegal.
    fn vote(&self, ctx: &QueryCtx) -> PlayerMask;

    /// Murder target for the queried cell.
    ///
    /// Must be a player in `ctx.alive`.
    fn murder(&self, ctx: &MurderCtx) -> PlayerId;
}

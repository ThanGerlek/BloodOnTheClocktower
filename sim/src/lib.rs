//! Interface stubs for one play of single-day Blood on the Clocktower.
//!
//! Types and the packing helpers ([`BitSet::from_ids`], [`SetPool::intern`],
//! [`PlayerMask`], [`CellTable::from_weights`], [`ScriptedDraw`]) are implemented.
//! [`Level0`], the script policies, and the belief, ban, and score reads those
//! policies use have bodies. The remaining game rules are [`todo!`] stubs. The
//! rustdoc on each stub is the contract shared by tests and implementations.
//! Replacing a stub must not change its signature.
//!
//! [`PlayerId`]`(0)` is seat P1 in the notes.
//!
//! Out of this crate: mixed strategies, a `World` coordinate for private
//! randomness, particles, a syntax tag on messages, the common-knowledge
//! connected component, and a stored ban list. Randomness is a [`Draw`]. There
//! is no `rand` dependency.
//!
//! Direct seats in [`seat`] are implemented: a script, a CLI prompt, and a
//! placeholder [`StubPolicy`]. They are not game rules. [`seat::SeatSpec`] is
//! the owned policy-or-chooser binding. [`SeatSpec`] remains the parameter of
//! [`play`]. [`play_driven`] is that same loop with a [`StageDriver`] supplying
//! the real actions.
//!
//! # Modules
//!
//! Records and ids live next to the rules that use them. [`policy`] is only the
//! trait and the two contexts. Level-0, level-k, and the phase-lock script live
//! in [`levelk`], so belief updates can depend on the trait without depending on
//! the engine. [`Focal`] lives in [`focal`]. [`Mirror`] lives in [`mirror`].
//! [`Margin`] lives in [`margin`]. [`Diagnose`] lives in [`diagnose`].

#![warn(missing_docs)]

pub mod bayes;
pub mod belief;
pub mod bitset;
pub mod cells;
pub mod claims;
pub mod diagnose;
pub mod draw;
pub mod driver;
pub mod engine;
pub mod focal;
pub mod game;
pub mod ids;
pub mod knowledge;
pub mod levelk;
pub mod margin;
pub mod mirror;
pub mod policy;
pub mod pool;
pub mod score;
pub mod scripts;
pub mod seat;
pub mod tail;
pub mod transcript;

pub use bayes::Bayes;
pub use belief::{
    certain, certain_extension, credence, expected_credence, replay, uniform, update_on_execution,
    update_on_statement, update_on_tail, CellTable, ModelFailure, ReplayTo,
};
pub use bitset::BitSet;
pub use cells::{observation_at, partition, CellPartition, Observation};
pub use claims::{compile, Claim};
pub use diagnose::Diagnose;
pub use draw::{Draw, ScriptedDraw};
pub use driver::{batch, BatchPlaySummary};
pub use engine::{
    play, play_driven, resolve_broadcast, setup_agent, AgentSnapshot, CappedPlay, CompletedPlay,
    DrivenError, DrivenSeat, DriverError, Engine, MurderTurn, Phase, PlayError, Run, SeatSpec,
    SeatTurn, SetupError, StageDriver,
};
pub use focal::Focal;
pub use game::{
    compile_predicate, enumerate_injections, try_from_rows, Alignment, Character, CharacterSpec,
    GameError, ParityOf, PredicateFormula, Roster, StaticGame,
};
pub use ids::{CellId, CharacterId, PlayerId, PlayerMask, RosterId, SetId};
pub use knowledge::{extension, holds_at, knows, knows_extension, Epistemic};
pub use levelk::{Level0, LevelK, SubmitUntilPublished};
pub use margin::Margin;
pub use mirror::Mirror;
pub use policy::{MurderCtx, Policy, QueryCtx};
pub use pool::SetPool;
pub use score::{execution_result, terminal_score, utilities, ScoreError};
pub use scripts::{Cover, DemonSupport, Reply, Respond, VoteGuess};
pub use seat::{
    Chooser, CliChooser, DirectMurderView, DirectPlayer, ScriptChooser, SeatView, StubPolicy,
    TalkChoice,
};
pub use tail::{occupied_cells_stay_silent, TailCheck};
pub use transcript::{check_talk, is_banned, Statement, TalkAction, Transcript, WorkingView};

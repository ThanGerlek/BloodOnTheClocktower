//! Deliberation actions, the stored prefix, and the working view a policy reads.
//!
//! The stored prefix ends at the last broadcast and includes silences that occurred
//! before that broadcast. The infinite silent tail is not a list of
//! [`Statement::Silence`] values and not a single stand-in silence. Trailing
//! silences sit in [`WorkingView::silent_run`] until a later broadcast commits
//! them, or until the tail drop discards them.

use crate::bitset::BitSet;
use crate::engine::PlayError;
use crate::ids::{PlayerId, SetId};

/// One player's submission in a deliberation stage.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum TalkAction {
    /// Submit nothing. Always legal, including after every message has been used.
    Silence,
    /// Submit `SetId`. Legal when this player has not yet broadcast that set.
    Say(SetId),
}

/// One public deliberation event in the stored prefix.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum Statement {
    /// Every player was silent, and a later broadcast committed this stage.
    Silence,
    /// `player` broadcast `message`.
    Said {
        /// Speaker whose submission was drawn.
        player: PlayerId,
        /// Set they submitted.
        message: SetId,
    },
}

/// Finite stored prefix. Inner statements are in play order.
#[derive(Clone, Eq, PartialEq, Debug, Default)]
pub struct Transcript(pub Vec<Statement>);

/// What a policy conditions on during deliberation.
///
/// `prefix` is the committed transcript. `silent_run` is the number of trailing
/// all-silence stages not yet committed. `tail_established` is true only after
/// the occupied-cell check has succeeded and those trailing stages have been
/// dropped from `silent_run`.
#[derive(Clone, Eq, PartialEq, Debug)]
pub struct WorkingView {
    /// Committed prefix.
    pub prefix: Transcript,
    /// Trailing silences not yet written into `prefix`.
    pub silent_run: u32,
    /// Whether the infinite tail has been established.
    pub tail_established: bool,
    /// Interned bitsets, indexed by [`SetId`].
    ///
    /// Empty during deliberation. [`crate::play`] copies the pool here before the
    /// vote, so a policy can read a broadcast without taking the pool. A missing
    /// id has not been issued.
    pub sets: Vec<BitSet>,
}

impl Default for WorkingView {
    fn default() -> Self {
        Self {
            prefix: Transcript::default(),
            silent_run: 0,
            tail_established: false,
            sets: Vec::new(),
        }
    }
}

/// Whether `player` has already broadcast `message` in `prefix`.
///
/// Silence is never banned. A set that was submitted and not drawn is not banned.
/// Another player's broadcast of the same set does not ban it for `player`.
pub fn is_banned(prefix: &Transcript, player: PlayerId, message: SetId) -> bool {
    prefix.0.iter().any(|statement| {
        matches!(
            statement,
            Statement::Said {
                player: speaker,
                message: said,
            } if *speaker == player && *said == message
        )
    })
}

/// Whether `action` is legal for `player` given the broadcasts in `prefix`.
///
/// [`TalkAction::Silence`] is always legal. [`TalkAction::Say`] is legal when
/// [`is_banned`] is false, including when the set was submitted earlier and not
/// drawn. A [`SetId`] the pool has never issued is still legal if it is not banned.
/// The engine accepts any id, not only ids from the claim language.
///
/// Returns [`PlayError::IllegalTalk`] when the action is banned.
#[allow(unused_variables)]
pub fn check_talk(
    prefix: &Transcript,
    player: PlayerId,
    action: TalkAction,
) -> Result<(), PlayError> {
    match action {
        TalkAction::Silence => Ok(()),
        TalkAction::Say(message) => {
            if is_banned(prefix, player, message) {
                Err(PlayError::IllegalTalk { player, action })
            } else {
                Ok(())
            }
        }
    }
}

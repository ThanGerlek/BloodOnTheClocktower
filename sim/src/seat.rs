//! Direct seats, and a placeholder policy that returns fixed legal actions.
//!
//! A direct seat is a [`Chooser`] behind a [`DirectPlayer`]. It is not a
//! [`crate::Policy`]. The occupied-cell tail check calls `Policy::talk` on
//! hypothetical views, so a prompt must not sit on that path.
//! [`TalkChoice::CommitSilence`] is the lookahead for a direct seat: silence on
//! every longer extension, and not a transcript entry.
//!
//! [`StubPolicy`] implements [`crate::Policy`] so a caller can hold a policy
//! that does not panic. It is not level 0 and not level-k. Those stay in
//! [`crate::levelk`].
//!
//! [`crate::SeatSpec`] is the parameter of [`crate::play`]. [`SeatSpec`] here is
//! the owned binding a matchup stores before that function learns about direct
//! seats. `play` does not take this type.

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::Arc;

use crate::cells::Observation;
use crate::game::{Alignment, StaticGame};
use crate::ids::{CharacterId, PlayerId, PlayerMask, SetId};
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::transcript::{Statement, TalkAction, Transcript, WorkingView};

/// What a direct seat sees at talk and at vote.
///
/// The cell table is not here. `own_talk` is this seat's submissions only,
/// including ones that were not drawn. There is no roster id, no other seat's
/// submissions, and no ballot.
#[derive(Clone, Copy)]
pub struct SeatView<'a> {
    /// Public rules. Character names are read from here.
    pub game: &'a StaticGame,
    /// This seat.
    pub me: PlayerId,
    /// Private signal dealt at setup.
    pub obs: &'a Observation,
    /// Working deliberation view. At vote, `tail_established` is set.
    pub view: &'a WorkingView,
    /// This seat's own deliberation submissions, in order.
    pub own_talk: &'a [TalkAction],
}

/// What a direct seat sees at murder.
///
/// [`crate::MurderCtx`] has the published execution result and the living set.
/// This view also has the ballot this seat cast. SimDef shows the demon that
/// ballot. A pure policy recovers it by being called again, so it is not on
/// `MurderCtx`.
#[derive(Clone, Copy)]
pub struct DirectMurderView<'a> {
    /// Deliberation view at the completed transcript.
    pub seat: SeatView<'a>,
    /// Published execution result. `None` means nobody was executed.
    pub executed: Option<PlayerId>,
    /// Living set after removing `executed`, when `executed` is `Some`.
    pub alive: PlayerMask,
    /// Ballot this seat submitted.
    pub own_ballot: PlayerMask,
}

/// Deliberation choice of a direct seat.
///
/// [`Self::CommitSilence`] is not a [`TalkAction`]. A policy cannot return it,
/// and it is not written into the transcript.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TalkChoice {
    /// Submit nothing this stage.
    Silence,
    /// Submit this set.
    Say(SetId),
    /// Stay silent on every longer extension.
    ///
    /// A later `play` treats this as the tail lookahead for this seat and does
    /// not prompt again.
    CommitSilence,
}

/// Picks actions from a [`SeatView`]. May block.
///
/// The engine, once it seats a direct player, calls these methods. It does not
/// call them on a hypothetical transcript.
pub trait Chooser {
    /// Show the private signal. `me` is this seat. Names come from `game`.
    fn show_setup(&mut self, game: &StaticGame, me: PlayerId, obs: &Observation);

    /// Choose silence, a set, or a commitment to stay silent.
    fn choose_talk(&mut self, view: &SeatView) -> TalkChoice;

    /// Choose any subset of the players. Empty is legal.
    fn choose_vote(&mut self, view: &SeatView) -> PlayerMask;

    /// Choose one player in `view.alive`.
    fn choose_murder(&mut self, view: &DirectMurderView) -> PlayerId;

    /// Show the utility this seat received. That number reveals the score.
    fn show_utility(&mut self, utility: f64);
}

/// One direct seat. Prompts its [`Chooser`] and remembers a silence commitment.
///
/// After [`TalkChoice::CommitSilence`], further [`Self::talk`] calls return that
/// choice and do not prompt. This seat does not store the round log, a roster
/// id, other ballots, or a ban list.
pub struct DirectPlayer {
    me: PlayerId,
    obs: Option<Observation>,
    committed: bool,
    chooser: Box<dyn Chooser>,
}

impl DirectPlayer {
    /// Seat `me` with `chooser`. The observation arrives in [`Self::setup`].
    pub fn new(me: PlayerId, chooser: Box<dyn Chooser>) -> Self {
        Self {
            me,
            obs: None,
            committed: false,
            chooser,
        }
    }

    /// This seat.
    pub fn id(&self) -> PlayerId {
        self.me
    }

    /// Private signal, once [`Self::setup`] has run.
    pub fn observation(&self) -> Option<Observation> {
        self.obs
    }

    /// Store `obs` and show it to the chooser.
    pub fn setup(&mut self, game: &StaticGame, obs: Observation) {
        self.obs = Some(obs);
        self.chooser.show_setup(game, self.me, &obs);
    }

    /// Prompt, unless this seat has already committed to silence.
    pub fn talk(&mut self, view: &SeatView) -> TalkChoice {
        if self.committed {
            return TalkChoice::CommitSilence;
        }
        let choice = self.chooser.choose_talk(view);
        if choice == TalkChoice::CommitSilence {
            self.committed = true;
        }
        choice
    }

    /// Prompt for a ballot.
    pub fn vote(&mut self, view: &SeatView) -> PlayerMask {
        self.chooser.choose_vote(view)
    }

    /// Prompt for a murder target.
    pub fn murder(&mut self, view: &DirectMurderView) -> PlayerId {
        self.chooser.choose_murder(view)
    }

    /// Show `utility` to the chooser.
    pub fn reveal_utility(&mut self, utility: f64) {
        self.chooser.show_utility(utility);
    }
}

/// In-memory chooser.
///
/// An empty talk queue returns [`TalkChoice::CommitSilence`]. The vote and the
/// murder target are fixed. [`Self::last_utility`] is the last value passed to
/// [`Chooser::show_utility`].
pub struct ScriptChooser {
    talks: VecDeque<TalkChoice>,
    vote: PlayerMask,
    murder: PlayerId,
    last_utility: Option<f64>,
    shown_setup: Option<(PlayerId, Observation)>,
}

impl ScriptChooser {
    /// Queue `talks`, then always return `vote` and `murder`.
    pub fn new(talks: Vec<TalkChoice>, vote: PlayerMask, murder: PlayerId) -> Self {
        Self {
            talks: VecDeque::from(talks),
            vote,
            murder,
            last_utility: None,
            shown_setup: None,
        }
    }

    /// Last utility shown, if [`Chooser::show_utility`] has run.
    pub fn last_utility(&self) -> Option<f64> {
        self.last_utility
    }

    /// Setup arguments from the last [`Chooser::show_setup`] call.
    pub fn shown_setup(&self) -> Option<(PlayerId, Observation)> {
        self.shown_setup
    }
}

impl Chooser for ScriptChooser {
    fn show_setup(&mut self, _game: &StaticGame, me: PlayerId, obs: &Observation) {
        self.shown_setup = Some((me, *obs));
    }

    fn choose_talk(&mut self, _view: &SeatView) -> TalkChoice {
        self.talks.pop_front().unwrap_or(TalkChoice::CommitSilence)
    }

    fn choose_vote(&mut self, _view: &SeatView) -> PlayerMask {
        self.vote
    }

    fn choose_murder(&mut self, _view: &DirectMurderView) -> PlayerId {
        self.murder
    }

    fn show_utility(&mut self, utility: f64) {
        self.last_utility = Some(utility);
    }
}

/// Prompt on `input` and write the view to `output`.
///
/// Talk reads `s`, `d`, or `say <set-id>`. A set this seat has already broadcast
/// is refused and the prompt repeats. That check reads the prefix. It does not
/// call [`crate::is_banned`]. Vote reads a comma-separated seat list. Empty is
/// legal. Murder reads one living seat.
///
/// End of input is [`TalkChoice::CommitSilence`], an empty ballot, or the lowest
/// living seat.
pub struct CliChooser<R, W> {
    input: R,
    output: W,
}

impl<R, W> CliChooser<R, W> {
    /// Read lines from `input` and write prompts to `output`.
    pub fn new(input: R, output: W) -> Self {
        Self { input, output }
    }

    /// The sink passed to [`Self::new`].
    pub fn output(&self) -> &W {
        &self.output
    }
}

impl<R: BufRead, W: Write> Chooser for CliChooser<R, W> {
    fn show_setup(&mut self, game: &StaticGame, me: PlayerId, obs: &Observation) {
        self.emit(&format_setup(game, me, obs));
    }

    fn choose_talk(&mut self, view: &SeatView) -> TalkChoice {
        self.emit(&format_talk(view));
        loop {
            let Some(line) = self.read_line() else {
                return TalkChoice::CommitSilence;
            };
            match parse_talk_line(&line) {
                Some(TalkChoice::Say(message))
                    if broadcast_by(&view.view.prefix, view.me, message) =>
                {
                    self.emit(&format!(
                        "set {} is already broadcast\n[s]ilence, [d]one, say <set-id>\n",
                        message.0
                    ));
                }
                Some(choice) => return choice,
                None => {
                    self.emit("enter s, d, or say <set-id>\n[s]ilence, [d]one, say <set-id>\n");
                }
            }
        }
    }

    fn choose_vote(&mut self, view: &SeatView) -> PlayerMask {
        let n = player_count(view.game);
        self.emit("Vote seats separated by commas, or empty:\n");
        loop {
            let Some(line) = self.read_line() else {
                return PlayerMask(0);
            };
            match parse_vote_line(&line, n) {
                Some(mask) => return mask,
                None => {
                    self.emit(&format!(
                        "enter a comma-separated list of seats in 0..{n}, or empty\n"
                    ));
                }
            }
        }
    }

    fn choose_murder(&mut self, view: &DirectMurderView) -> PlayerId {
        self.emit(&format_murder(view));
        loop {
            let Some(line) = self.read_line() else {
                return lowest_living(view.alive);
            };
            match parse_murder_line(&line, view.alive) {
                Some(player) => return player,
                None => self.emit("enter one living seat\n"),
            }
        }
    }

    fn show_utility(&mut self, utility: f64) {
        self.emit(&format!("Utility: {utility}\n"));
    }
}

impl<R: BufRead, W: Write> CliChooser<R, W> {
    fn emit(&mut self, text: &str) {
        let _ = self.output.write_all(text.as_bytes());
        let _ = self.output.flush();
    }

    fn read_line(&mut self) -> Option<String> {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line),
        }
    }
}

/// Owned matchup entry: a pure policy, or a direct chooser.
///
/// This is not [`crate::SeatSpec`]. `play` still takes that type. A later `play`
/// can branch on this enum: real actions from the chooser, and tail lookahead
/// from [`TalkChoice::CommitSilence`] instead of hypothetical `Policy::talk`.
pub enum SeatSpec {
    /// Pure policy. `Send + Sync` so seats can be shared across a batch later.
    Policy(Arc<dyn Policy + Send + Sync>),
    /// Human or script. Not called on a hypothetical transcript.
    Direct(Box<dyn Chooser>),
}

/// Placeholder policy.
///
/// Talk is silence and does not intern. Vote is an empty mask. Murder is the
/// lowest living [`PlayerId`] other than the queried seat when one exists,
/// otherwise the lowest living id. An empty living set returns [`PlayerId`]`(0)`.
///
/// The table, the cell, and the pool are not read. This is not [`crate::Level0`].
#[derive(Copy, Clone, Debug, Default)]
pub struct StubPolicy;

impl Policy for StubPolicy {
    fn talk(&self, _ctx: &QueryCtx, _pool: &mut SetPool) -> TalkAction {
        TalkAction::Silence
    }

    fn vote(&self, _ctx: &QueryCtx) -> PlayerMask {
        PlayerMask(0)
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        lowest_other_living(ctx.alive, ctx.query.me)
    }
}

/// `s`, `d`, or `say <set-id>`. Anything else is `None`.
fn parse_talk_line(line: &str) -> Option<TalkChoice> {
    let line = line.trim();
    if line == "s" {
        Some(TalkChoice::Silence)
    } else if line == "d" {
        Some(TalkChoice::CommitSilence)
    } else if let Some(rest) = line.strip_prefix("say ") {
        let id = rest.trim().parse().ok()?;
        Some(TalkChoice::Say(SetId(id)))
    } else {
        None
    }
}

/// Comma-separated seats in `0..n`, or empty. Seats at or above `n` are `None`.
fn parse_vote_line(line: &str, n: usize) -> Option<PlayerMask> {
    let line = line.trim();
    if line.is_empty() {
        return Some(PlayerMask(0));
    }
    let mut mask = PlayerMask(0);
    for part in line.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        let id: u16 = part.parse().ok()?;
        if id as usize >= n || id >= 64 {
            return None;
        }
        mask.insert(PlayerId(id));
    }
    Some(mask)
}

/// One seat whose bit is set in `alive`.
fn parse_murder_line(line: &str, alive: PlayerMask) -> Option<PlayerId> {
    let id: u16 = line.trim().parse().ok()?;
    if id >= 64 {
        return None;
    }
    let player = PlayerId(id);
    if alive.contains(player) {
        Some(player)
    } else {
        None
    }
}

/// Whether `player` has already broadcast `message` in `prefix`.
///
/// Another seat's broadcast of the same set does not count. Silence does not
/// count. This is the ban rule, read off the prefix so callers do not hit the
/// `is_banned` stub.
fn broadcast_by(prefix: &Transcript, player: PlayerId, message: SetId) -> bool {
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

fn player_count(game: &StaticGame) -> usize {
    game.rosters
        .first()
        .map(|roster| roster.0.len())
        .or_else(|| game.char_of.first().map(Vec::len))
        .unwrap_or(0)
}

fn format_setup(game: &StaticGame, me: PlayerId, obs: &Observation) -> String {
    let (name, alignment) = character_label(game, obs.character);
    let predicate = if obs.predicate_holds {
        "predicate holds"
    } else {
        "predicate does not hold"
    };
    let demon = match obs.demon_player {
        Some(player) => format!("demon is {}", format_seat(player)),
        None => "demon is none".to_string(),
    };
    format!(
        "You are {}.\n{name}, {alignment}, {predicate}, {demon}.\n",
        format_seat(me)
    )
}

fn character_label(game: &StaticGame, id: CharacterId) -> (String, &'static str) {
    match game.characters.get(id.0 as usize) {
        Some(character) => {
            let alignment = match character.alignment {
                Alignment::Good => "Good",
                Alignment::Evil => "Evil",
            };
            (character.name.clone(), alignment)
        }
        None => (format!("character {}", id.0), "unknown"),
    }
}

fn format_talk(view: &SeatView) -> String {
    let mut text = String::from("Transcript:\n");
    if view.view.prefix.0.is_empty() {
        text.push_str("  (none)\n");
    } else {
        for statement in &view.view.prefix.0 {
            text.push_str("  ");
            text.push_str(&format_statement(statement));
            text.push('\n');
        }
    }
    text.push_str(&format!("Silent run: {}\n", view.view.silent_run));
    text.push_str("Your submissions:\n");
    if view.own_talk.is_empty() {
        text.push_str("  (none)\n");
    } else {
        for action in view.own_talk {
            text.push_str("  ");
            text.push_str(&format_action(action));
            text.push('\n');
        }
    }
    text.push_str("[s]ilence, [d]one, say <set-id>\n");
    text
}

fn format_murder(view: &DirectMurderView) -> String {
    let executed = match view.executed {
        Some(player) => format_seat(player),
        None => "nobody".to_string(),
    };
    let ballot = if view.own_ballot.0 == 0 {
        "empty".to_string()
    } else {
        format_mask(view.own_ballot)
    };
    format!(
        "Executed: {executed}.\nLiving: {}.\nYour ballot: {ballot}.\nChoose one living seat:\n",
        format_mask(view.alive)
    )
}

fn format_statement(statement: &Statement) -> String {
    match statement {
        Statement::Silence => "silence".to_string(),
        Statement::Said { player, message } => {
            format!("{} said set {}", format_seat(*player), message.0)
        }
    }
}

fn format_action(action: &TalkAction) -> String {
    match action {
        TalkAction::Silence => "silence".to_string(),
        TalkAction::Say(message) => format!("say {}", message.0),
    }
}

fn format_seat(player: PlayerId) -> String {
    format!("seat {} (P{})", player.0, u32::from(player.0) + 1)
}

fn format_mask(mask: PlayerMask) -> String {
    let mut labels = Vec::new();
    let mut bits = mask.0;
    let mut id = 0u16;
    while bits != 0 && id < 64 {
        if bits & 1 == 1 {
            labels.push(format_seat(PlayerId(id)));
        }
        bits >>= 1;
        id += 1;
    }
    if labels.is_empty() {
        "nobody".to_string()
    } else {
        labels.join(", ")
    }
}

/// Lowest set bit, or [`PlayerId`]`(0)` when `alive` is empty.
fn lowest_living(alive: PlayerMask) -> PlayerId {
    let bit = alive.0.trailing_zeros();
    if bit >= 64 {
        PlayerId(0)
    } else {
        PlayerId(bit as u16)
    }
}

/// Lowest living seat other than `me`, or the lowest living seat, or seat 0.
fn lowest_other_living(alive: PlayerMask, me: PlayerId) -> PlayerId {
    let mut others = alive;
    if me.0 < 64 {
        others.remove(me);
    }
    if others.0 == 0 {
        lowest_living(alive)
    } else {
        lowest_living(others)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::Cursor;
    use std::rc::Rc;

    use super::*;
    use crate::belief::CellTable;
    use crate::bitset::BitSet;
    use crate::cells::CellPartition;
    use crate::game::{Alignment, Character, Roster};
    use crate::ids::RosterId;

    fn character(name: &str, alignment: Alignment) -> Character {
        Character {
            name: name.to_string(),
            alignment,
            demon: alignment == Alignment::Evil,
            predicate: BitSet::from_ids(0, Vec::<RosterId>::new()),
        }
    }

    fn game_with(name: &str, alignment: Alignment) -> StaticGame {
        StaticGame {
            characters: vec![character(name, alignment)],
            rosters: vec![Roster(vec![CharacterId(0), CharacterId(0), CharacterId(0)])],
            char_of: Vec::new(),
            align_of: Vec::new(),
            demon_of: Vec::new(),
            good_count: Vec::new(),
            evil_count: Vec::new(),
        }
    }

    fn empty_view() -> WorkingView {
        WorkingView::default()
    }

    struct Watched {
        script: ScriptChooser,
        setup: Rc<Cell<Option<(PlayerId, Observation)>>>,
        utility: Rc<Cell<Option<f64>>>,
    }

    impl Chooser for Watched {
        fn show_setup(&mut self, game: &StaticGame, me: PlayerId, obs: &Observation) {
            self.setup.set(Some((me, *obs)));
            self.script.show_setup(game, me, obs);
        }

        fn choose_talk(&mut self, view: &SeatView) -> TalkChoice {
            self.script.choose_talk(view)
        }

        fn choose_vote(&mut self, view: &SeatView) -> PlayerMask {
            self.script.choose_vote(view)
        }

        fn choose_murder(&mut self, view: &DirectMurderView) -> PlayerId {
            self.script.choose_murder(view)
        }

        fn show_utility(&mut self, utility: f64) {
            self.utility.set(Some(utility));
            self.script.show_utility(utility);
        }
    }

    #[test]
    fn direct_player_runs_the_script_and_stops_prompting_after_commit() {
        let game = game_with("Imp", Alignment::Evil);
        let obs = Observation {
            character: CharacterId(0),
            predicate_holds: true,
            demon_player: Some(PlayerId(2)),
        };
        let setup = Rc::new(Cell::new(None));
        let utility = Rc::new(Cell::new(None));
        let watched = Watched {
            script: ScriptChooser::new(
                vec![
                    TalkChoice::Say(SetId(4)),
                    TalkChoice::CommitSilence,
                    TalkChoice::Say(SetId(9)),
                ],
                PlayerMask(0b011),
                PlayerId(2),
            ),
            setup: Rc::clone(&setup),
            utility: Rc::clone(&utility),
        };
        let mut player = DirectPlayer::new(PlayerId(1), Box::new(watched));
        player.setup(&game, obs);

        let view_obs = obs;
        let working = empty_view();
        let seat = SeatView {
            game: &game,
            me: PlayerId(1),
            obs: &view_obs,
            view: &working,
            own_talk: &[],
        };
        assert_eq!(player.talk(&seat), TalkChoice::Say(SetId(4)));
        assert_eq!(player.talk(&seat), TalkChoice::CommitSilence);
        assert_eq!(
            player.talk(&seat),
            TalkChoice::CommitSilence,
            "a later talk must not take the next scripted say"
        );
        assert_eq!(player.vote(&seat), PlayerMask(0b011));
        let murder = DirectMurderView {
            seat,
            executed: None,
            alive: PlayerMask::full(3),
            own_ballot: PlayerMask(0b011),
        };
        assert_eq!(player.murder(&murder), PlayerId(2));
        player.reveal_utility(0.5);

        assert_eq!(setup.get(), Some((PlayerId(1), obs)));
        assert_eq!(utility.get(), Some(0.5));
        assert_eq!(player.id(), PlayerId(1));
        assert_eq!(player.observation(), Some(obs));
    }

    #[test]
    fn empty_script_commits_and_records_utility() {
        let game = game_with("Chef", Alignment::Good);
        let obs = Observation {
            character: CharacterId(0),
            predicate_holds: false,
            demon_player: None,
        };
        let mut script = ScriptChooser::new(Vec::new(), PlayerMask(0), PlayerId(0));
        script.show_setup(&game, PlayerId(0), &obs);
        assert_eq!(script.shown_setup(), Some((PlayerId(0), obs)));
        let working = empty_view();
        let seat = SeatView {
            game: &game,
            me: PlayerId(0),
            obs: &obs,
            view: &working,
            own_talk: &[],
        };
        assert_eq!(script.choose_talk(&seat), TalkChoice::CommitSilence);
        script.show_utility(1.0);
        assert_eq!(script.last_utility(), Some(1.0));
    }

    #[test]
    fn parsers_accept_the_prompt_language() {
        assert_eq!(parse_talk_line("s\n"), Some(TalkChoice::Silence));
        assert_eq!(parse_talk_line(" d "), Some(TalkChoice::CommitSilence));
        assert_eq!(parse_talk_line("say 4"), Some(TalkChoice::Say(SetId(4))));
        assert_eq!(parse_talk_line("say  12"), Some(TalkChoice::Say(SetId(12))));
        assert_eq!(parse_talk_line("S"), None);
        assert_eq!(parse_talk_line("say"), None);
        assert_eq!(parse_talk_line(""), None);

        assert_eq!(parse_vote_line("  ", 3), Some(PlayerMask(0)));
        assert_eq!(parse_vote_line("0, 2", 3), Some(PlayerMask(0b101)));
        assert_eq!(parse_vote_line("3", 3), None);
        assert_eq!(parse_vote_line("0,", 3), None);
        assert_eq!(parse_vote_line("x", 3), None);

        let alive = PlayerMask(0b011);
        assert_eq!(parse_murder_line("1", alive), Some(PlayerId(1)));
        assert_eq!(parse_murder_line("2", alive), None);
        assert_eq!(parse_murder_line("no", alive), None);
    }

    #[test]
    fn ban_is_this_seats_broadcast_only() {
        let prefix = Transcript(vec![
            Statement::Said {
                player: PlayerId(1),
                message: SetId(3),
            },
            Statement::Silence,
            Statement::Said {
                player: PlayerId(0),
                message: SetId(4),
            },
        ]);
        assert!(!broadcast_by(&prefix, PlayerId(0), SetId(3)));
        assert!(broadcast_by(&prefix, PlayerId(0), SetId(4)));
        assert!(!broadcast_by(&prefix, PlayerId(0), SetId(5)));
    }

    #[test]
    fn cli_session_rejects_a_banned_say_then_votes_and_murders() {
        let game = game_with("Imp", Alignment::Evil);
        let obs = Observation {
            character: CharacterId(0),
            predicate_holds: true,
            demon_player: Some(PlayerId(2)),
        };
        let input = "say 7\nd\n0,2\n1\n";
        let mut cli = CliChooser::new(Cursor::new(input), Vec::new());
        cli.show_setup(&game, PlayerId(0), &obs);

        let prefix = Transcript(vec![Statement::Said {
            player: PlayerId(0),
            message: SetId(7),
        }]);
        let working = WorkingView {
            prefix,
            silent_run: 1,
            tail_established: false,
            sets: Vec::new(),
        };
        let own_talk = [TalkAction::Say(SetId(7))];
        let seat = SeatView {
            game: &game,
            me: PlayerId(0),
            obs: &obs,
            view: &working,
            own_talk: &own_talk,
        };
        assert_eq!(cli.choose_talk(&seat), TalkChoice::CommitSilence);

        let vote_view = SeatView {
            game: &game,
            me: PlayerId(0),
            obs: &obs,
            view: &working,
            own_talk: &own_talk,
        };
        assert_eq!(cli.choose_vote(&vote_view), PlayerMask(0b101));

        let murder = DirectMurderView {
            seat: vote_view,
            executed: Some(PlayerId(2)),
            alive: PlayerMask(0b011),
            own_ballot: PlayerMask(0b101),
        };
        assert_eq!(cli.choose_murder(&murder), PlayerId(1));

        let output = String::from_utf8(cli.output().clone()).expect("prompt is utf-8");
        assert!(output.contains("Imp"), "{output}");
        assert!(output.contains("seat 2 (P3)"), "{output}");
        assert!(output.contains("predicate holds"), "{output}");
        assert!(output.contains("set 7 is already broadcast"), "{output}");
        assert!(output.contains("Silent run: 1"), "{output}");
        assert!(output.contains("Executed: seat 2 (P3)"), "{output}");
    }

    #[test]
    fn cli_eof_ends_each_phase() {
        let game = game_with("Chef", Alignment::Good);
        let obs = Observation {
            character: CharacterId(0),
            predicate_holds: false,
            demon_player: None,
        };
        let mut cli = CliChooser::new(Cursor::new(""), Vec::new());
        let working = empty_view();
        let seat = SeatView {
            game: &game,
            me: PlayerId(0),
            obs: &obs,
            view: &working,
            own_talk: &[],
        };
        assert_eq!(cli.choose_talk(&seat), TalkChoice::CommitSilence);
        assert_eq!(cli.choose_vote(&seat), PlayerMask(0));
        let murder = DirectMurderView {
            seat,
            executed: None,
            alive: PlayerMask(0b110),
            own_ballot: PlayerMask(0),
        };
        assert_eq!(cli.choose_murder(&murder), PlayerId(1));
    }

    fn query_parts() -> (StaticGame, CellPartition, CellTable, WorkingView) {
        let game = StaticGame {
            characters: Vec::new(),
            rosters: Vec::new(),
            char_of: Vec::new(),
            align_of: Vec::new(),
            demon_of: Vec::new(),
            good_count: Vec::new(),
            evil_count: Vec::new(),
        };
        let cells = CellPartition {
            cell_id: Vec::new(),
            members: Vec::new(),
            cell_obs: Vec::new(),
        };
        let table = CellTable::from_weights(&[]);
        let view = WorkingView::default();
        (game, cells, table, view)
    }

    #[test]
    fn stub_policy_returns_fixed_actions() {
        let (game, cells, table, view) = query_parts();
        let ctx = QueryCtx {
            game: &game,
            cells: &cells,
            table: &table,
            view: &view,
            me: PlayerId(1),
            cell: crate::ids::CellId(0),
        };
        let mut pool = SetPool::new();
        assert_eq!(StubPolicy.talk(&ctx, &mut pool), TalkAction::Silence);
        assert!(pool.is_empty());
        assert_eq!(StubPolicy.vote(&ctx), PlayerMask(0));

        let murder_of = |alive: PlayerMask, me: PlayerId| {
            let ctx = QueryCtx {
                game: &game,
                cells: &cells,
                table: &table,
                view: &view,
                me,
                cell: crate::ids::CellId(0),
            };
            StubPolicy.murder(&MurderCtx {
                query: ctx,
                executed: None,
                alive,
            })
        };
        assert_eq!(murder_of(PlayerMask::full(3), PlayerId(1)), PlayerId(0));
        assert_eq!(murder_of(PlayerMask::full(3), PlayerId(0)), PlayerId(1));
        assert_eq!(murder_of(PlayerMask(0b100), PlayerId(2)), PlayerId(2));
        assert_eq!(murder_of(PlayerMask(0), PlayerId(0)), PlayerId(0));
    }
}

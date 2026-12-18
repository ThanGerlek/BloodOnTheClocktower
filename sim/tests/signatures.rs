//! Names every public item so the stub surface cannot disappear.
//!
//! This file does not call game rules and does not assert behavior.

#![allow(dead_code)]

use sim::{
    batch, certain, certain_extension, check_talk, compile, compile_predicate, credence,
    enumerate_injections, execution_result, expected_credence, extension, holds_at, is_banned,
    knows, knows_extension, observation_at, occupied_cells_stay_silent, partition, play, replay,
    resolve_broadcast, setup_agent, terminal_score, try_from_rows, uniform, update_on_execution,
    update_on_statement, update_on_tail, utilities, AgentSnapshot, Alignment, BatchPlaySummary,
    BitSet, CappedPlay, CellId, CellPartition, CellTable, Character, CharacterId, CharacterSpec,
    Chooser, Claim, CliChooser, CompletedPlay, Cover, DemonSupport, Diagnose, DirectMurderView,
    DirectPlayer, Draw, Engine, Epistemic, Focal, GameError, Level0, LevelK, Margin, Mirror,
    ModelFailure, MurderCtx, Observation, Phase, PlayError, PlayerId, PlayerMask, Policy,
    PredicateFormula, QueryCtx, ReplayTo, Reply, Respond, Roster, RosterId, Run, ScoreError,
    ScriptChooser, ScriptedDraw, SeatSpec, SeatView, SetId, SetPool, SetupError, Statement,
    StaticGame, StubPolicy, SubmitUntilPublished, TailCheck, TalkAction, TalkChoice, Transcript,
    VoteGuess, WorkingView,
};

#[test]
fn public_api_is_named() {
    let _ = touch_observation;
    let _ = touch_partition;
    let _ = touch_character;
    let _ = touch_spec;
    let _ = touch_game;
    let _ = touch_engine;
    let _ = touch_agent;
    let _ = touch_completed;
    let _ = touch_capped;
    let _ = touch_view;
    let _ = touch_query;
    let _ = touch_murder;
    let _ = touch_seat;
    let _ = touch_summary;
    let _ = touch_table_flags;

    let _ = touch_alignment;
    let _ = touch_formula;
    let _ = touch_game_error;
    let _ = touch_claim;
    let _ = touch_epistemic;
    let _ = touch_phase;
    let _ = touch_run;
    let _ = touch_play_error;
    let _ = touch_setup_error;
    let _ = touch_score_error;
    let _ = touch_tail;
    let _ = touch_replay;
    let _ = touch_level0;
    let _ = touch_vote_guess;
    let _ = touch_statement;
    let _ = touch_talk;
    let _ = touch_talk_choice;
    let _ = touch_seat_view;
    let _ = touch_direct_murder;
    let _ = touch_owned_seat;
    let _ = touch_script_chooser;
    let _ = touch_cli_chooser;

    lock_sig(DirectPlayer::new as fn(PlayerId, Box<dyn Chooser>) -> DirectPlayer);
    lock_sig(DirectPlayer::id as fn(&DirectPlayer) -> PlayerId);
    lock_sig(DirectPlayer::observation as fn(&DirectPlayer) -> Option<Observation>);
    lock_sig(DirectPlayer::setup as fn(&mut DirectPlayer, &StaticGame, Observation));
    lock_sig(DirectPlayer::talk as fn(&mut DirectPlayer, &SeatView) -> TalkChoice);
    lock_sig(DirectPlayer::vote as fn(&mut DirectPlayer, &SeatView) -> PlayerMask);
    lock_sig(DirectPlayer::murder as fn(&mut DirectPlayer, &DirectMurderView) -> PlayerId);
    lock_sig(DirectPlayer::reveal_utility as fn(&mut DirectPlayer, f64));
    lock_sig(ScriptChooser::new as fn(Vec<TalkChoice>, PlayerMask, PlayerId) -> ScriptChooser);
    lock_sig(ScriptChooser::last_utility as fn(&ScriptChooser) -> Option<f64>);
    lock_sig(ScriptChooser::shown_setup as fn(&ScriptChooser) -> Option<(PlayerId, Observation)>);
    lock_sig(
        CliChooser::<std::io::Cursor<Vec<u8>>, Vec<u8>>::new
            as fn(
                std::io::Cursor<Vec<u8>>,
                Vec<u8>,
            ) -> CliChooser<std::io::Cursor<Vec<u8>>, Vec<u8>>,
    );
    lock_sig(
        CliChooser::<std::io::Cursor<Vec<u8>>, Vec<u8>>::output
            as fn(&CliChooser<std::io::Cursor<Vec<u8>>, Vec<u8>>) -> &Vec<u8>,
    );
    lock_policy(StubPolicy::talk, StubPolicy::vote, StubPolicy::murder);
    lock_policy(Cover::talk, Cover::vote, Cover::murder);
    lock_policy(Focal::talk, Focal::vote, Focal::murder);
    lock_policy(Mirror::talk, Mirror::vote, Mirror::murder);
    lock_policy(Margin::talk, Margin::vote, Margin::murder);
    lock_policy(Diagnose::talk, Diagnose::vote, Diagnose::murder);
    lock_policy(Reply::talk, Reply::vote, Reply::murder);
    lock_policy(DemonSupport::talk, DemonSupport::vote, DemonSupport::murder);
    lock_policy(Respond::talk, Respond::vote, Respond::murder);

    lock_sig(BitSet::from_ids as fn(usize, Vec<RosterId>) -> BitSet);
    lock_sig(BitSet::roster_count as fn(&BitSet) -> usize);
    lock_sig(BitSet::contains as fn(&BitSet, RosterId) -> bool);
    let _ = BitSet::iter;
    lock_sig(BitSet::and as fn(&BitSet, &BitSet) -> BitSet);
    lock_sig(BitSet::or as fn(&BitSet, &BitSet) -> BitSet);
    lock_sig(BitSet::complement as fn(&BitSet) -> BitSet);
    lock_sig(BitSet::is_subset as fn(&BitSet, &BitSet) -> bool);
    lock_sig(BitSet::intersects as fn(&BitSet, &BitSet) -> bool);
    lock_sig(BitSet::count as fn(&BitSet) -> usize);

    lock_sig(PlayerMask::full as fn(usize) -> PlayerMask);
    lock_sig(PlayerMask::contains as fn(PlayerMask, PlayerId) -> bool);
    lock_sig(PlayerMask::insert as fn(&mut PlayerMask, PlayerId));
    lock_sig(PlayerMask::remove as fn(&mut PlayerMask, PlayerId));
    lock_sig(PlayerMask::count as fn(PlayerMask) -> usize);

    lock_sig(SetPool::new as fn() -> SetPool);
    lock_sig(SetPool::intern as fn(&mut SetPool, BitSet) -> SetId);
    lock_sig(SetPool::get as fn(&SetPool, SetId) -> &BitSet);
    lock_sig(SetPool::len as fn(&SetPool) -> usize);
    lock_sig(SetPool::is_empty as fn(&SetPool) -> bool);

    lock_sig(CellTable::from_weights as fn(&[Vec<f64>]) -> CellTable);
    lock_sig(CellTable::player_count as fn(&CellTable) -> usize);
    lock_sig(CellTable::roster_count as fn(&CellTable) -> usize);
    lock_sig(CellTable::log_weight as fn(&CellTable, PlayerId, RosterId) -> f64);
    lock_sig(CellTable::weight as fn(&CellTable, PlayerId, RosterId) -> f64);
    lock_sig(CellTable::model_failed as fn(&CellTable, PlayerId, CellId) -> bool);
    lock_sig(
        CellTable::positive_support as fn(&CellTable, &CellPartition, PlayerId, CellId) -> BitSet,
    );

    lock_sig(ScriptedDraw::new as fn(Vec<usize>) -> ScriptedDraw);
    lock_sig(<ScriptedDraw as Draw>::uniform as fn(&mut ScriptedDraw, usize) -> usize);
    lock_policy(Level0::talk, Level0::vote, Level0::murder);
    lock_policy(LevelK::talk, LevelK::vote, LevelK::murder);
    lock_policy(
        SubmitUntilPublished::talk,
        SubmitUntilPublished::vote,
        SubmitUntilPublished::murder,
    );

    lock_sig(try_from_rows as fn(Vec<CharacterSpec>, Vec<Roster>) -> Result<StaticGame, GameError>);
    lock_sig(
        compile_predicate
            as fn(&PredicateFormula, &[Character], &[Roster]) -> Result<BitSet, GameError>,
    );
    lock_sig(
        enumerate_injections as fn(usize, Vec<CharacterSpec>) -> Result<StaticGame, GameError>,
    );
    lock_sig(observation_at as fn(&StaticGame, PlayerId, RosterId) -> Observation);
    lock_sig(partition as fn(&StaticGame) -> CellPartition);
    lock_sig(knows as fn(&CellPartition, PlayerId, RosterId, &BitSet) -> bool);
    lock_sig(knows_extension as fn(&CellPartition, PlayerId, &BitSet) -> BitSet);
    lock_sig(extension as fn(&Epistemic, &CellPartition, &CellTable) -> BitSet);
    lock_sig(holds_at as fn(&Epistemic, &CellPartition, &CellTable, RosterId) -> bool);
    lock_sig(uniform as fn(&StaticGame, &CellPartition) -> CellTable);
    lock_sig(certain as fn(&CellTable, &CellPartition, PlayerId, RosterId, &BitSet) -> bool);
    lock_sig(certain_extension as fn(&CellTable, &CellPartition, PlayerId, &BitSet) -> BitSet);
    lock_sig(credence as fn(&CellTable, &CellPartition, PlayerId, CellId, &BitSet) -> f64);
    lock_sig(
        expected_credence
            as fn(&CellTable, &CellPartition, PlayerId, CellId, PlayerId, &BitSet) -> f64,
    );
    lock_sig(update_on_statement as UpdateStatement);
    lock_sig(update_on_tail as UpdateTail);
    lock_sig(update_on_execution as UpdateExecution);
    lock_sig(replay as ReplayFn);
    lock_sig(compile as fn(&Claim, &QueryCtx, &mut SetPool) -> SetId);
    lock_sig(is_banned as fn(&Transcript, PlayerId, SetId) -> bool);
    lock_sig(check_talk as fn(&Transcript, PlayerId, TalkAction) -> Result<(), PlayError>);
    lock_sig(execution_result as fn(&[PlayerMask], usize) -> Option<PlayerId>);
    lock_sig(
        terminal_score
            as fn(
                &StaticGame,
                RosterId,
                Option<PlayerId>,
                Option<PlayerId>,
            ) -> Result<f64, ScoreError>,
    );
    lock_sig(utilities as fn(&StaticGame, RosterId, f64) -> Vec<f64>);
    lock_sig(occupied_cells_stay_silent as TailFn);
    lock_sig(resolve_broadcast as fn(&[TalkAction], usize) -> Result<Statement, PlayError>);
    lock_sig(setup_agent as SetupFn);
    lock_sig(play as PlayFn);
    lock_sig(batch as BatchFn);

    let _ = std::any::type_name::<PlayerId>();
    let _ = std::any::type_name::<CharacterId>();
    let _ = std::any::type_name::<RosterId>();
    let _ = std::any::type_name::<SetId>();
    let _ = std::any::type_name::<CellId>();
    let _ = std::any::type_name::<Roster>();
    let _ = std::any::type_name::<Transcript>();
    let _ = std::any::type_name::<ModelFailure>();
    let _ = std::any::type_name::<LevelK>();
    let _ = std::any::type_name::<dyn Draw>();
    let _ = std::any::type_name::<dyn Policy>();
}

type UpdateStatement = fn(
    &mut CellTable,
    &StaticGame,
    &CellPartition,
    &mut SetPool,
    &dyn Policy,
    &WorkingView,
    &Statement,
) -> Vec<ModelFailure>;

type UpdateTail = fn(
    &mut CellTable,
    &StaticGame,
    &CellPartition,
    &mut SetPool,
    &dyn Policy,
    &WorkingView,
    u32,
    u32,
) -> Vec<ModelFailure>;

type UpdateExecution = fn(
    &mut CellTable,
    &StaticGame,
    &CellPartition,
    &dyn Policy,
    &WorkingView,
    Option<PlayerId>,
) -> Vec<ModelFailure>;

type ReplayFn = fn(
    &StaticGame,
    &CellPartition,
    &mut SetPool,
    &dyn Policy,
    &Transcript,
    ReplayTo,
    u32,
    u32,
) -> CellTable;

type TailFn = fn(
    &StaticGame,
    &CellPartition,
    &mut SetPool,
    &[(PlayerId, CellId)],
    &[CellTable],
    &[&dyn Policy],
    &[&dyn Policy],
    &WorkingView,
    u32,
    u32,
) -> TailCheck;

type SetupFn = fn(
    &StaticGame,
    &CellPartition,
    PlayerId,
    Observation,
    u32,
    u32,
) -> Result<AgentSnapshot, SetupError>;

type PlayFn =
    fn(&StaticGame, &mut SetPool, &[SeatSpec], &mut dyn Draw, u32) -> Result<Run, PlayError>;

type BatchFn = fn(
    &StaticGame,
    &SetPool,
    &[SeatSpec],
    &mut dyn Draw,
    usize,
    u32,
) -> Result<Vec<BatchPlaySummary>, PlayError>;

fn lock_sig<T>(_: T) {}

fn lock_policy<P: Policy>(
    talk: fn(&P, &QueryCtx, &mut SetPool) -> TalkAction,
    vote: fn(&P, &QueryCtx) -> PlayerMask,
    murder: fn(&P, &MurderCtx) -> PlayerId,
) {
    let _ = (talk, vote, murder);
}

fn touch_observation(obs: &Observation) {
    let _ = (obs.character, obs.predicate_holds, obs.demon_player);
}

fn touch_partition(cells: &CellPartition) {
    let _ = (&cells.cell_id, &cells.members, &cells.cell_obs);
}

fn touch_character(character: &Character) {
    let _ = (
        &character.name,
        character.alignment,
        character.demon,
        &character.predicate,
    );
}

fn touch_spec(spec: &CharacterSpec) {
    let _ = (&spec.name, spec.alignment, spec.demon, &spec.predicate);
}

fn touch_game(game: &StaticGame) {
    let _ = (
        &game.characters,
        &game.rosters,
        &game.char_of,
        &game.align_of,
        &game.demon_of,
        &game.good_count,
        &game.evil_count,
    );
}

fn touch_engine(engine: &Engine) {
    let _ = (
        engine.roster,
        &engine.transcript,
        &engine.round_log,
        &engine.votes,
        engine.executed,
        engine.murdered,
        engine.alive,
        engine.phase,
        engine.score,
        engine.tail_established,
        engine.silent_run,
    );
}

fn touch_agent(agent: &AgentSnapshot) {
    let _ = (
        agent.me,
        agent.obs,
        agent.cell,
        agent.true_level,
        agent.attributes,
        &agent.table,
    );
}

fn touch_completed(play: &CompletedPlay) {
    let _ = (
        play.roster,
        &play.prefix,
        &play.round_log,
        &play.votes,
        play.executed,
        play.murdered,
        play.alive,
        play.score,
        &play.utilities,
        &play.agents,
    );
}

fn touch_capped(play: &CappedPlay) {
    let _ = (play.roster, &play.prefix, play.silent_run, &play.round_log);
}

fn touch_view(view: &WorkingView) {
    let _ = (&view.prefix, view.silent_run, view.tail_established);
}

fn touch_query(ctx: &QueryCtx) {
    let _ = (ctx.game, ctx.cells, ctx.table, ctx.view, ctx.me, ctx.cell);
}

fn touch_murder(ctx: &MurderCtx) {
    let _ = (&ctx.query, ctx.executed, ctx.alive);
}

fn touch_seat(seat: &SeatSpec) {
    let _ = (
        seat.true_policy,
        seat.attributed_policy,
        seat.true_level,
        seat.attributes,
    );
}

fn touch_summary(summary: &BatchPlaySummary) {
    let _ = (
        summary.score,
        summary.executed,
        summary.prefix_len,
        summary.capped,
    );
}

fn touch_table_flags(failure: &ModelFailure) {
    let _ = (failure.player, failure.cell);
}

fn touch_alignment(alignment: Alignment) -> u8 {
    match alignment {
        Alignment::Good => 0,
        Alignment::Evil => 1,
    }
}

fn touch_formula(formula: &PredicateFormula) -> u8 {
    match formula {
        PredicateFormula::SeatIs(_, _) => 0,
        PredicateFormula::SeatAlign(_, _) => 1,
        PredicateFormula::SeatIsDemon(_) => 2,
        PredicateFormula::RelativeDemon { .. } => 8,
        PredicateFormula::RelativeAlign { .. } => 9,
        PredicateFormula::RelativeIs { .. } => 10,
        PredicateFormula::InPlay(_) => 11,
        PredicateFormula::Parity { .. } => 12,
        PredicateFormula::And(_) => 3,
        PredicateFormula::Or(_) => 4,
        PredicateFormula::Not(_) => 5,
        PredicateFormula::True => 6,
        PredicateFormula::False => 7,
    }
}

fn touch_game_error(error: &GameError) -> u8 {
    match error {
        GameError::TooFewPlayers { .. } => 0,
        GameError::TooManyPlayers { .. } => 1,
        GameError::DuplicateName { .. } => 2,
        GameError::DemonNotEvil { .. } => 3,
        GameError::DuplicateCharacter { .. } => 4,
        GameError::DemonCount { .. } => 5,
        GameError::GoodMinority { .. } => 6,
        GameError::UnevenRoster { .. } => 7,
        GameError::BadSeat { .. } => 8,
        GameError::BadCharacter { .. } => 9,
        GameError::EmptyUrs => 10,
        GameError::PoolSmallerThanTable { .. } => 11,
    }
}

fn touch_claim(claim: &Claim) -> u8 {
    match claim {
        Claim::SeatIs(_, _) => 0,
        Claim::SeatAlign(_, _) => 1,
        Claim::SeatIsDemon(_) => 2,
        Claim::PredicateHolds(_) => 3,
        Claim::OwnCell => 4,
        Claim::Knows(_, _) => 5,
        Claim::Certain(_, _) => 6,
        Claim::And(_) => 7,
        Claim::Or(_) => 8,
        Claim::Not(_) => 9,
    }
}

fn touch_epistemic(query: &Epistemic) -> u8 {
    match query {
        Epistemic::Prop(_) => 0,
        Epistemic::Knows(_, _) => 1,
        Epistemic::Certain(_, _) => 2,
        Epistemic::And(_) => 3,
        Epistemic::Or(_) => 4,
        Epistemic::Not(_) => 5,
    }
}

fn touch_phase(phase: Phase) -> u8 {
    match phase {
        Phase::Deliberation => 0,
        Phase::Execution => 1,
        Phase::Murder => 2,
        Phase::Terminal => 3,
    }
}

fn touch_run(run: &Run) -> u8 {
    match run {
        Run::Completed(_) => 0,
        Run::Capped(_) => 1,
    }
}

fn touch_play_error(error: &PlayError) -> u8 {
    match error {
        PlayError::IllegalTalk { .. } => 0,
        PlayError::IllegalVote { .. } => 1,
        PlayError::IllegalMurder { .. } => 2,
        PlayError::PlayerCountMismatch { .. } => 3,
        PlayError::BadSpeakerIndex { .. } => 4,
    }
}

fn touch_setup_error(error: SetupError) -> u8 {
    match error {
        SetupError::NoMatchingCell { .. } => 0,
        SetupError::AmbiguousCell { .. } => 1,
    }
}

fn touch_score_error(error: ScoreError) -> u8 {
    match error {
        ScoreError::MurderAfterDemonExecution { .. } => 0,
        ScoreError::MissingMurder { .. } => 1,
        ScoreError::IllegalMurderTarget { .. } => 2,
    }
}

fn touch_tail(check: TailCheck) -> u8 {
    match check {
        TailCheck::Established => 0,
        TailCheck::WouldSpeak => 1,
        TailCheck::Cap => 2,
    }
}

fn touch_replay(through: &ReplayTo) -> u8 {
    match through {
        ReplayTo::AfterTail => 0,
        ReplayTo::AfterExecution { .. } => 1,
    }
}

fn touch_level0(level: Level0) -> u8 {
    match level {
        Level0::Silent => 0,
        Level0::BroadcastCell => 1,
        Level0::Deceive => 2,
    }
}

fn touch_vote_guess(guess: VoteGuess) -> u8 {
    match guess {
        VoteGuess::Singleton => 0,
        VoteGuess::DemonSupport => 1,
    }
}

fn touch_statement(statement: &Statement) -> u8 {
    match statement {
        Statement::Silence => 0,
        Statement::Said { .. } => 1,
    }
}

fn touch_talk(action: TalkAction) -> u8 {
    match action {
        TalkAction::Silence => 0,
        TalkAction::Say(_) => 1,
    }
}

fn touch_talk_choice(choice: TalkChoice) -> u8 {
    match choice {
        TalkChoice::Silence => 0,
        TalkChoice::Say(_) => 1,
        TalkChoice::CommitSilence => 2,
    }
}

fn touch_seat_view(view: &SeatView) {
    let _ = (view.game, view.me, view.obs, view.view, view.own_talk);
}

fn touch_direct_murder(view: &DirectMurderView) {
    let _ = (&view.seat, view.executed, view.alive, view.own_ballot);
}

fn touch_owned_seat(seat: &sim::seat::SeatSpec) -> u8 {
    match seat {
        sim::seat::SeatSpec::Policy(_) => 0,
        sim::seat::SeatSpec::Direct(_) => 1,
    }
}

fn touch_script_chooser(chooser: &mut ScriptChooser) {
    let _ = chooser as &mut dyn Chooser;
}

fn touch_cli_chooser(chooser: &mut CliChooser<std::io::Cursor<Vec<u8>>, Vec<u8>>) {
    let _ = chooser as &mut dyn Chooser;
}

//! Log-weight updates, `C`, credence, and replay.

use sim::{
    certain, credence, expected_credence, holds_at, knows, occupied_cells_stay_silent, play,
    replay, uniform, update_on_execution, update_on_statement, update_on_tail, CellId, CellTable,
    Epistemic, PlayerId, PlayerMask, QueryCtx, ReplayTo, RosterId, ScriptedDraw, SeatSpec, SetId,
    SetPool, Statement, TailCheck, TalkAction, Transcript, WorkingView,
};

use crate::common::{
    assert_rational, assert_support, assert_weight, empty_vote, failed_cells, full_set, id_set,
    murder_seat0, pid, silent_talk, six, six_cells, uniform_weights, FnPolicy, PlayScript,
    RoundScript, ScriptPolicy,
};

fn members_of(ctx: &QueryCtx) -> Vec<u32> {
    ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize]
        .iter()
        .map(|roster| roster.0)
        .collect()
}

fn say_named(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    let ids = members_of(ctx);
    let set = if ctx.me == pid(0) && ids == [2u32, 3] {
        Some(vec![0u32])
    } else if ctx.me == pid(1) && ids == [2u32, 4] {
        Some(vec![1u32])
    } else if ctx.me == pid(2) && ids == [3u32, 5] {
        Some(vec![2u32])
    } else {
        None
    };
    match set {
        Some(ids) => TalkAction::Say(pool.intern(id_set(6, &ids))),
        None => TalkAction::Silence,
    }
}

fn intern_message(pool: &mut SetPool, ids: &[u32]) -> SetId {
    pool.intern(id_set(6, ids))
}

#[test]
fn from_weights_stores_logarithms_and_does_not_renormalize() {
    let table = CellTable::from_weights(&[vec![2.0, 0.0], vec![0.0, 2.0]]);
    assert_eq!(table.player_count(), 2);
    assert_eq!(table.roster_count(), 2);
    assert_rational(table.weight(pid(0), RosterId(0)), 2, 1, "unnormalized");
    assert_weight(&table, pid(0), RosterId(1), 0, 1);
    let log = table.log_weight(pid(0), RosterId(0));
    assert!(
        (log - 2.0_f64.ln()).abs() <= 1e-12,
        "log_weight is ln(2), got {log}"
    );
    assert!(!table.model_failed(pid(0), CellId(0)));
}

#[test]
#[should_panic(expected = "non-negative")]
fn from_weights_rejects_a_negative_weight() {
    let _ = CellTable::from_weights(&[vec![-0.1, 1.0]]);
}

#[test]
#[should_panic(expected = "expected 2")]
fn from_weights_rejects_a_ragged_row() {
    let _ = CellTable::from_weights(&[vec![1.0, 0.0], vec![1.0]]);
}

#[test]
fn uniform_is_one_over_cell_size_and_credence_reads_the_row() {
    let game = six();
    let cells = six_cells();
    let table = uniform(&game, &cells);
    assert_weight(&table, pid(0), RosterId(2), 1, 2);
    assert_weight(&table, pid(0), RosterId(3), 1, 2);
    assert_weight(&table, pid(1), RosterId(1), 1, 1);
    assert_weight(&table, pid(1), RosterId(0), 1, 2);
    let phi = id_set(6, &[3]);
    assert_rational(
        credence(&table, &cells, pid(1), CellId(3), &phi),
        1,
        1,
        "singleton",
    );
    assert_rational(
        expected_credence(&table, &cells, pid(0), CellId(1), pid(1), &phi),
        1,
        2,
        "P1's expected credence that the roster is 3",
    );
}

#[test]
fn a_broadcast_uses_one_over_speaker_count_and_updates_every_cell() {
    let cells = six_cells();
    let mut table = CellTable::from_weights(&uniform_weights(&cells));
    let mut pool = SetPool::new();
    let policy = FnPolicy {
        talk_fn: say_named,
        vote_fn: empty_vote,
        murder_fn: murder_seat0,
    };
    let b = intern_message(&mut pool, &[1]);
    let statement = Statement::Said {
        player: pid(1),
        message: b,
    };
    let failures = update_on_statement(
        &mut table,
        &six(),
        &cells,
        &mut pool,
        &policy,
        &WorkingView::default(),
        &statement,
    );
    assert_weight(&table, pid(0), RosterId(2), 1, 1);
    assert_weight(&table, pid(0), RosterId(3), 0, 1);
    assert_weight(&table, pid(0), RosterId(4), 1, 1);
    assert_weight(&table, pid(0), RosterId(5), 0, 1);
    assert_weight(&table, pid(0), RosterId(0), 1, 2);
    assert_weight(&table, pid(0), RosterId(1), 1, 2);
    assert_weight(&table, pid(1), RosterId(2), 1, 3);
    assert_weight(&table, pid(1), RosterId(4), 2, 3);
    assert_weight(&table, pid(1), RosterId(1), 1, 1);
    assert_weight(&table, pid(2), RosterId(4), 1, 1);
    assert_weight(&table, pid(2), RosterId(1), 0, 1);
    assert_weight(&table, pid(2), RosterId(2), 1, 1);
    assert_support(&table, &cells, pid(0), CellId(1), &[2]);
    assert_eq!(failed_cells(&table, &cells, pid(0)), vec![0]);
    assert_eq!(failed_cells(&table, &cells, pid(1)), vec![0, 1, 3]);
    assert_eq!(failed_cells(&table, &cells, pid(2)), vec![0, 3]);
    assert!(failures
        .iter()
        .any(|failure| failure.player == pid(0) && failure.cell == CellId(0)));
    assert_eq!(
        cells.members[0][1].iter().map(|r| r.0).collect::<Vec<_>>(),
        vec![2, 3]
    );
}

#[test]
fn an_emptied_cell_restores_its_pre_statement_weights() {
    let cells = six_cells();
    let mut weights = uniform_weights(&cells);
    weights[0][0] = 0.2;
    weights[0][1] = 0.8;
    let mut table = CellTable::from_weights(&weights);
    let mut pool = SetPool::new();
    let policy = FnPolicy {
        talk_fn: say_named,
        vote_fn: empty_vote,
        murder_fn: murder_seat0,
    };
    let statement = Statement::Said {
        player: pid(1),
        message: intern_message(&mut pool, &[1]),
    };
    let _ = update_on_statement(
        &mut table,
        &six(),
        &cells,
        &mut pool,
        &policy,
        &WorkingView::default(),
        &statement,
    );
    assert_weight(&table, pid(0), RosterId(0), 1, 5);
    assert_weight(&table, pid(0), RosterId(1), 4, 5);
    assert!(table.model_failed(pid(0), CellId(0)));
}

#[test]
fn silence_leaves_a_later_speaker_in_place_and_the_tail_update_zeros_them() {
    let cells = six_cells();
    let prior = uniform_weights(&cells);
    let mut silenced = CellTable::from_weights(&prior);
    let mut tailed = CellTable::from_weights(&prior);
    let mut pool = SetPool::new();
    let policy = FnPolicy {
        talk_fn: speak_on_longer_run,
        vote_fn: empty_vote,
        murder_fn: murder_seat0,
    };
    let view = WorkingView::default();
    let _ = update_on_statement(
        &mut silenced,
        &six(),
        &cells,
        &mut pool,
        &policy,
        &view,
        &Statement::Silence,
    );
    assert_weight(&silenced, pid(0), RosterId(2), 1, 2);
    assert_weight(&silenced, pid(0), RosterId(3), 1, 2);
    assert!(failed_cells(&silenced, &cells, pid(0)).is_empty());

    let _ = update_on_tail(&mut tailed, &six(), &cells, &mut pool, &policy, &view, 8, 0);
    assert_weight(&tailed, pid(0), RosterId(2), 0, 1);
    assert_weight(&tailed, pid(0), RosterId(3), 1, 1);
    assert!(!tailed.model_failed(pid(0), CellId(1)));
    assert!(tailed.model_failed(pid(1), CellId(2)));
    assert_weight(&tailed, pid(1), RosterId(2), 1, 2);
    assert_weight(&tailed, pid(1), RosterId(4), 1, 2);
}

#[test]
fn occupied_cells_can_finish_while_a_counterfactual_would_still_speak() {
    let game = six();
    let cells = six_cells();
    let tables = vec![
        CellTable::from_weights(&uniform_weights(&cells)),
        CellTable::from_weights(&uniform_weights(&cells)),
        CellTable::from_weights(&uniform_weights(&cells)),
    ];
    let policy = FnPolicy {
        talk_fn: speak_on_longer_run,
        vote_fn: empty_vote,
        murder_fn: murder_seat0,
    };
    let policies: [&dyn sim::Policy; 3] = [&policy, &policy, &policy];
    let occupied = [
        (pid(0), CellId(1)),
        (pid(1), CellId(3)),
        (pid(2), CellId(3)),
    ];
    let mut pool = SetPool::new();
    let check = occupied_cells_stay_silent(
        &game,
        &cells,
        &mut pool,
        &occupied,
        &tables,
        &policies,
        &policies,
        &WorkingView::default(),
        8,
        0,
    );
    assert_eq!(check, TailCheck::Established);

    let late = FnPolicy {
        talk_fn: speak_after_five,
        vote_fn: empty_vote,
        murder_fn: murder_seat0,
    };
    let late_policies: [&dyn sim::Policy; 3] = [&late, &late, &late];
    assert_eq!(
        occupied_cells_stay_silent(
            &game,
            &cells,
            &mut pool,
            &occupied,
            &tables,
            &late_policies,
            &late_policies,
            &WorkingView::default(),
            3,
            0,
        ),
        TailCheck::Cap
    );
    assert_eq!(
        occupied_cells_stay_silent(
            &game,
            &cells,
            &mut pool,
            &occupied,
            &tables,
            &late_policies,
            &late_policies,
            &WorkingView::default(),
            8,
            0,
        ),
        TailCheck::WouldSpeak
    );
}

#[test]
fn execution_keeps_two_ballot_vectors_that_share_a_result() {
    let cells = six_cells();
    let mut table = CellTable::from_weights(&uniform_weights(&cells));
    let policy = FnPolicy {
        talk_fn: silent_talk,
        vote_fn: split_ballots,
        murder_fn: murder_seat0,
    };
    let view = WorkingView {
        prefix: Transcript::default(),
        silent_run: 0,
        tail_established: true,
        sets: Vec::new(),
    };
    let _ = update_on_execution(&mut table, &six(), &cells, &policy, &view, Some(pid(0)));
    assert_weight(&table, pid(0), RosterId(2), 1, 2);
    assert_weight(&table, pid(0), RosterId(3), 1, 2);
    assert_weight(&table, pid(0), RosterId(4), 0, 1);
    assert_weight(&table, pid(0), RosterId(5), 1, 1);
    assert!(!table.model_failed(pid(1), CellId(2)));
}

fn id_mask(seats: &[u16]) -> PlayerMask {
    let mut mask = PlayerMask(0);
    for seat in seats {
        mask.insert(PlayerId(*seat));
    }
    mask
}

#[test]
fn knowledge_ignores_weights_and_certainty_follows_support() {
    let cells = six_cells();
    let mut weights = uniform_weights(&cells);
    weights[0][2] = 0.0;
    weights[0][3] = 1.0;
    let table = CellTable::from_weights(&weights);
    let lying = id_set(6, &[0, 1, 3, 4, 5]);
    assert!(!knows(&cells, pid(0), RosterId(3), &lying));
    assert!(certain(&table, &cells, pid(0), RosterId(3), &lying));
    let full = full_set(6);
    for player in 0..3 {
        for roster in 0..6 {
            assert!(knows(&cells, pid(player), RosterId(roster), &full));
        }
    }
    let mixed = Epistemic::Knows(
        pid(0),
        Box::new(Epistemic::Certain(pid(0), Box::new(Epistemic::Prop(lying)))),
    );
    assert!(holds_at(&mixed, &cells, &table, RosterId(3)));
}

#[test]
fn replay_matches_the_prefix_one_tail_update_and_the_execution_update() {
    let game = six();
    let cells = six_cells();
    let mut pool = SetPool::new();
    let policy = FnPolicy {
        talk_fn: silent_talk,
        vote_fn: vote_for_two,
        murder_fn: murder_seat0,
    };
    let prefix = Transcript(vec![Statement::Silence]);
    let replayed = replay(
        &game,
        &cells,
        &mut pool,
        &policy,
        &prefix,
        ReplayTo::AfterExecution {
            executed: Some(pid(2)),
        },
        8,
        1,
    );
    let mut manual = uniform(&game, &cells);
    let view = WorkingView {
        prefix: Transcript::default(),
        silent_run: 0,
        tail_established: false,
        sets: Vec::new(),
    };
    let _ = update_on_statement(
        &mut manual,
        &game,
        &cells,
        &mut pool,
        &policy,
        &view,
        &Statement::Silence,
    );
    let _ = update_on_tail(&mut manual, &game, &cells, &mut pool, &policy, &view, 8, 1);
    let completed = WorkingView {
        prefix: prefix.clone(),
        silent_run: 0,
        tail_established: true,
        sets: Vec::new(),
    };
    let _ = update_on_execution(
        &mut manual,
        &game,
        &cells,
        &policy,
        &completed,
        Some(pid(2)),
    );
    for player in 0..3 {
        for roster in 0..6 {
            let left = manual.log_weight(pid(player), RosterId(roster));
            let right = replayed.log_weight(pid(player), RosterId(roster));
            assert!(
                left == right || (left.is_nan() && right.is_nan()),
                "player {player} roster {roster}: manual {left} replay {right}"
            );
        }
    }
}

#[test]
fn entering_execution_zeros_a_counterfactual_that_would_speak_later() {
    let game = six();
    let cells = six_cells();
    let policy = FnPolicy {
        talk_fn: speak_on_longer_run,
        vote_fn: vote_for_two,
        murder_fn: murder_seat0,
    };
    let seats: Vec<SeatSpec> = (0..3)
        .map(|_| SeatSpec {
            true_policy: &policy,
            attributed_policy: &policy,
            true_level: 0,
            attributes: 0,
        })
        .collect();
    let mut pool = SetPool::new();
    let mut draw = ScriptedDraw::new(vec![3]);
    let run = play(&game, &mut pool, &seats, &mut draw, 8).expect("completed");
    let sim::Run::Completed(done) = run else {
        panic!("occupied cells are silent on every extension");
    };
    assert!(done.prefix.0.is_empty());
    assert_eq!(done.score, 1.0);
    let agent = &done.agents[0];
    assert_weight(&agent.table, pid(0), RosterId(2), 0, 1);
    assert_weight(&agent.table, pid(0), RosterId(3), 1, 1);
    let _ = cells;
}

#[test]
fn a_play_table_matches_replay() {
    let game = six();
    let script = PlayScript {
        roster_index: 0,
        rounds: vec![RoundScript {
            submissions: vec![TalkAction::Silence; 3],
            speaker: 0,
        }],
        votes: vec![id_mask(&[0]); 3],
        murder: pid(1),
    };
    let policy = ScriptPolicy { script: &script };
    let seats: Vec<SeatSpec> = (0..3)
        .map(|_| SeatSpec {
            true_policy: &policy,
            attributed_policy: &policy,
            true_level: 0,
            attributes: 0,
        })
        .collect();
    let mut pool = SetPool::new();
    let mut draw = script.draw();
    let sim::Run::Completed(done) = play(&game, &mut pool, &seats, &mut draw, 8).expect("play")
    else {
        panic!("silence completes");
    };
    let cells = sim::partition(&game);
    let replayed = replay(
        &game,
        &cells,
        &mut pool,
        &policy,
        &done.prefix,
        ReplayTo::AfterExecution {
            executed: done.executed,
        },
        8,
        done.round_log.len() as u32,
    );
    for roster in 0..6 {
        let cached = done.agents[0].table.log_weight(pid(0), RosterId(roster));
        let rebuilt = replayed.log_weight(pid(0), RosterId(roster));
        assert_eq!(cached, rebuilt, "roster {roster}");
    }
}

fn speak_on_longer_run(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    if ctx.me == pid(1) && members_of(ctx) == [2u32, 4] && ctx.view.silent_run >= 1 {
        TalkAction::Say(pool.intern(id_set(6, &[4])))
    } else {
        TalkAction::Silence
    }
}

fn speak_after_five(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    if ctx.view.silent_run >= 5 {
        TalkAction::Say(pool.intern(id_set(6, &[0])))
    } else {
        TalkAction::Silence
    }
}

fn split_ballots(ctx: &QueryCtx) -> PlayerMask {
    match (ctx.me.0, members_of(ctx).as_slice()) {
        (0, [2, 3]) => id_mask(&[0, 1]),
        (0, [4, 5]) => id_mask(&[1]),
        (1, [2, 4]) => id_mask(&[0]),
        (1, [3]) => id_mask(&[0, 1]),
        (2, [1, 4]) => id_mask(&[1]),
        _ => id_mask(&[0]),
    }
}

fn vote_for_two(_ctx: &QueryCtx) -> PlayerMask {
    id_mask(&[2])
}

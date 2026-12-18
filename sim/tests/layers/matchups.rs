//! Seated plays of the six-roster game. The attributed policy is level 0.
//!
//! Goods who announce their cells leave one roster. A Cover line is off that
//! path, so the likelihood update restores the pre-statement weights and the
//! lie does not move the posterior. Respond's two guesses then cast the same
//! ballot. The empty mask wins the tie. That abstention is the result.

use sim::{
    partition, play, Alignment, Bayes, BitSet, CellId, CellPartition, CellTable, Character, CharacterId,
    CompletedPlay, Cover, Diagnose, Focal, Level0, LevelK, Margin, Mirror, MurderCtx, Observation,
    PlayerId, PlayerMask, Policy, QueryCtx, Respond, Roster, RosterId, Run, ScriptedDraw, SeatSpec,
    SetPool, Statement, StaticGame, VoteGuess, WorkingView,
};

use crate::common::six;

#[test]
fn broadcast_cell_identifies_the_roster_and_executes_the_demon() {
    let game = six();
    let cells = partition(&game);
    let policy = Level0::BroadcastCell;
    for roster in 0..game.rosters.len() {
        let (done, pool) = play_roster(
            &game,
            roster,
            &[&policy, &policy, &policy],
            &[0, 0, 0],
            &policy,
            8,
        );
        assert_said(&done, &pool, &cell_lines(&cells, roster), roster);
        let demon = game.demon_of[roster];
        assert_eq!(done.votes, vec![singleton(demon); 3], "roster {roster}");
        assert_eq!(done.executed, Some(demon), "roster {roster}");
        assert_eq!(done.murdered, None, "roster {roster}");
        assert_eq!(done.score, 1.0, "roster {roster}");
    }
}

#[test]
fn cover_demon_loses_to_level0_goods() {
    let game = six();
    let cells = partition(&game);
    let good = Level0::BroadcastCell;
    let evil = Cover;
    for roster in 0..game.rosters.len() {
        let demon = game.demon_of[roster];
        let policies = policies_by_demon(demon, &evil, &good);
        let (done, pool) = play_roster(&game, roster, &policies, &[0, 0, 0], &good, 8);
        assert_said(&done, &pool, &cover_lines(&game, &cells, roster), roster);
        assert_eq!(done.votes, level0_votes(&game, roster), "roster {roster}");
        assert_eq!(done.executed, Some(demon), "roster {roster}");
        assert_eq!(done.murdered, None, "roster {roster}");
        assert_eq!(done.score, 1.0, "roster {roster}");
    }
}

#[test]
fn respond_singleton_abstains_and_the_execution_fails() {
    let game = six();
    let cells = partition(&game);
    let good = Respond {
        guess: VoteGuess::Singleton,
    };
    assert_respond_abstains(&game, &cells, &good);
}

#[test]
fn respond_demon_support_abstains_the_same_way() {
    let game = six();
    let cells = partition(&game);
    let good = Respond {
        guess: VoteGuess::DemonSupport,
    };
    assert_respond_abstains(&game, &cells, &good);
}

fn assert_respond_abstains(game: &StaticGame, cells: &CellPartition, good: &Respond) {
    let evil = Cover;
    let attributed = Level0::BroadcastCell;
    for roster in 0..game.rosters.len() {
        let demon = game.demon_of[roster];
        let policies = policies_by_demon(demon, &evil, good);
        let (done, pool) = play_roster(game, roster, &policies, &[0, 0, 0], &attributed, 8);
        assert_said(&done, &pool, &cover_lines(game, cells, roster), roster);
        assert_eq!(done.votes, respond_votes(game, roster), "roster {roster}");
        assert_eq!(done.executed, None, "roster {roster}");
        assert_eq!(
            done.murdered,
            Some(lowest_good(game, roster)),
            "roster {roster}"
        );
        assert_eq!(done.score, 0.5, "roster {roster}");
    }
}

#[test]
fn level1_vote_is_empty_when_level0_already_executes_the_demon() {
    let (game, cells, table) = certain_demon(PlayerId(2));
    let view = finished_view();
    let query = ctx(&game, &cells, &table, &view, PlayerId(0), CellId(0));
    let level = LevelK::new(1);
    let respond = Respond {
        guess: VoteGuess::Singleton,
    };
    assert_eq!(level.vote(&query), PlayerMask(0));
    assert_eq!(respond.vote(&query), PlayerMask(0));
}

#[test]
fn level1_vote_hedges_the_two_demon_blocs() {
    let (game, cells, table) = two_demon_hedge();
    let view = finished_view();
    let query = ctx(&game, &cells, &table, &view, PlayerId(0), CellId(0));
    let level = LevelK::new(1);
    let respond = Respond {
        guess: VoteGuess::Singleton,
    };
    let hedge = mask(&[1, 2]);
    assert_eq!(level.vote(&query), hedge);
    assert_eq!(respond.vote(&query), hedge);
}

#[test]
fn level1_murder_picks_the_lowest_good() {
    let (game, cells, table) = certain_demon(PlayerId(0));
    let view = finished_view();
    let query = ctx(&game, &cells, &table, &view, PlayerId(0), CellId(0));
    let murder = MurderCtx {
        query,
        executed: None,
        alive: PlayerMask::full(3),
    };
    let level = LevelK::new(1);
    assert_eq!(level.murder(&murder), PlayerId(1));
    assert_eq!(Level0::Silent.murder(&murder), PlayerId(1));
}

#[test]
fn level1_good_abstains_against_cover() {
    let game = six();
    let good = Level0::BroadcastCell;
    let searching = LevelK::new(1);
    let evil = Cover;
    let roster = 3;
    let demon = game.demon_of[roster];
    assert_eq!(demon, PlayerId(2));
    let policies: [&dyn Policy; 3] = [&searching, &good, &evil];
    let (done, _) = play_roster(&game, roster, &policies, &[1, 0, 0], &good, 32);
    assert_eq!(
        done.votes,
        vec![PlayerMask(0), singleton(demon), singleton(frame_of(demon))]
    );
    assert_eq!(done.executed, None);
    assert_eq!(done.murdered, Some(PlayerId(0)));
    assert_eq!(done.score, 0.5);
}

#[test]
fn focal_seats_record_the_public_execution() {
    let game = six();
    let policy = Focal;
    // Focal name, then the demon's dissent when that name is the demon.
    // Rosters 0, 1, and 2 execute the framed seat. Rosters 3, 4, and 5 execute the demon.
    let expected = [
        (vec![2u16, 2, 2], Some(2u16), Some(1u16), 0.0),
        (vec![1, 1, 1], Some(1), Some(2), 0.0),
        (vec![2, 2, 2], Some(2), Some(0), 0.0),
        (vec![2, 2, 0], Some(2), None, 1.0),
        (vec![1, 0, 1], Some(1), None, 1.0),
        (vec![2, 2, 0], Some(2), None, 1.0),
    ];
    for (roster, (votes, executed, murdered, score)) in expected.into_iter().enumerate() {
        let (done, _) = play_roster(
            &game,
            roster,
            &[&policy, &policy, &policy],
            &[0, 0, 0],
            &policy,
            32,
        );
        assert_eq!(
            done.votes,
            votes.into_iter().map(singleton_seat).collect::<Vec<_>>(),
            "roster {roster}"
        );
        assert_eq!(done.executed, executed.map(PlayerId), "roster {roster}");
        assert_eq!(done.murdered, murdered.map(PlayerId), "roster {roster}");
        assert_eq!(done.score, score, "roster {roster}");
    }
}

#[test]
fn focal_level0_and_level1_finish_one_play() {
    let game = six();
    let focal = Focal;
    let announcer = Level0::BroadcastCell;
    let searching = LevelK::new(1);
    let (done, _) = play_roster(
        &game,
        0,
        &[&focal, &announcer, &searching],
        &[0, 0, 1],
        &announcer,
        32,
    );
    assert_eq!(done.votes.len(), 3);
}

#[test]
fn diagnose_table_executes_the_demon() {
    let game = six();
    let cells = partition(&game);
    let policy = Diagnose;
    for roster in 0..game.rosters.len() {
        let (done, pool) = play_roster(
            &game,
            roster,
            &[&policy, &policy, &policy],
            &[0, 0, 0],
            &Level0::BroadcastCell,
            8,
        );
        assert_said(&done, &pool, &cell_lines(&cells, roster), roster);
        let demon = game.demon_of[roster];
        let good = lowest_good(&game, roster);
        let votes: Vec<PlayerMask> = (0..3)
            .map(|seat| {
                if PlayerId(seat as u16) == demon {
                    singleton(good)
                } else {
                    singleton(demon)
                }
            })
            .collect();
        assert_eq!(done.votes, votes, "roster {roster}");
        assert_eq!(done.executed, Some(demon), "roster {roster}");
        assert_eq!(done.murdered, None, "roster {roster}");
        assert_eq!(done.score, 1.0, "roster {roster}");
    }
}

#[test]
fn mirror_table_executes_only_when_the_shared_frame_misses_the_truth() {
    let game = six();
    let policy = Mirror;
    // The frame is a function of the demon seat, not of the true roster. Rosters
    // 2 and 3 are the worlds that frame was not built for, so their coalitions
    // stay unique. The other four keep two coherent demons, and the preserved
    // good abstains.
    let executes = [false, false, true, true, false, false];
    for roster in 0..game.rosters.len() {
        let (done, _) = play_roster(
            &game,
            roster,
            &[&policy, &policy, &policy],
            &[0, 0, 0],
            &Level0::BroadcastCell,
            8,
        );
        let demon = game.demon_of[roster];
        if executes[roster] {
            assert_eq!(done.executed, Some(demon), "roster {roster}");
            assert_eq!(done.murdered, None, "roster {roster}");
            assert_eq!(done.score, 1.0, "roster {roster}");
        } else {
            assert_eq!(done.executed, None, "roster {roster}");
            let murdered = done.murdered.expect("murder");
            assert_eq!(
                game.align_of[roster][murdered.0 as usize],
                Alignment::Good,
                "roster {roster}"
            );
            assert_eq!(done.score, 0.5, "roster {roster}");
        }
    }
}

#[test]
fn margin_table_abstains_and_the_demon_kills_a_good() {
    let game = six();
    let policy = Margin;
    // Goods refute before they repeat a cell, and a refutation contains every
    // roster whose cell misses the lie. Those extra rosters stay inside the
    // band, so at most one Good names the demon. One vote is short of half.
    for roster in 0..game.rosters.len() {
        let (done, _) = play_roster(
            &game,
            roster,
            &[&policy, &policy, &policy],
            &[0, 0, 0],
            &Level0::BroadcastCell,
            8,
        );
        assert_eq!(done.executed, None, "roster {roster}");
        let murdered = done.murdered.expect("murder");
        assert_eq!(
            game.align_of[roster][murdered.0 as usize],
            Alignment::Good,
            "roster {roster}"
        );
        assert_ne!(murdered, game.demon_of[roster], "roster {roster}");
        assert_eq!(done.score, 0.5, "roster {roster}");
    }
}

fn singleton_seat(seat: u16) -> PlayerMask {
    singleton(PlayerId(seat))
}

fn policies_by_demon<'a>(
    demon: PlayerId,
    evil: &'a dyn Policy,
    good: &'a dyn Policy,
) -> [&'a dyn Policy; 3] {
    let mut policies = [good, good, good];
    policies[demon.0 as usize] = evil;
    policies
}

fn play_roster(
    game: &StaticGame,
    roster: usize,
    true_policies: &[&dyn Policy],
    levels: &[u32],
    attributed: &dyn Policy,
    stage_cap: u32,
) -> (CompletedPlay, SetPool) {
    let seats: Vec<SeatSpec> = true_policies
        .iter()
        .zip(levels)
        .map(|(policy, level)| SeatSpec {
            true_policy: *policy,
            attributed_policy: attributed,
            true_level: *level,
            attributes: 0,
        })
        .collect();
    let mut pool = SetPool::new();
    let mut values = vec![roster];
    values.extend(std::iter::repeat_n(0, 40));
    let mut draw = ScriptedDraw::new(values);
    let run = play(game, &mut pool, &seats, &mut draw, stage_cap)
        .unwrap_or_else(|err| panic!("roster {roster}: {err:?}"));
    let Run::Completed(done) = run else {
        panic!("roster {roster} hit the stage cap");
    };
    (done, pool)
}

fn assert_said(done: &CompletedPlay, pool: &SetPool, expected: &[BitSet], roster: usize) {
    assert_eq!(
        done.prefix.0.len(),
        expected.len(),
        "roster {roster} prefix {:?}",
        done.prefix
    );
    for (seat, statement) in done.prefix.0.iter().enumerate() {
        let Statement::Said { player, message } = *statement else {
            panic!("roster {roster} stored a silence");
        };
        assert_eq!(player, PlayerId(seat as u16), "roster {roster}");
        assert_eq!(
            pool.get(message),
            &expected[seat],
            "roster {roster} seat {seat}"
        );
    }
}

fn cell_lines(cells: &CellPartition, roster: usize) -> Vec<BitSet> {
    (0..3)
        .map(|seat| occupied_cell(cells, seat, roster))
        .collect()
}

fn cover_lines(game: &StaticGame, cells: &CellPartition, roster: usize) -> Vec<BitSet> {
    let demon = game.demon_of[roster];
    (0..3)
        .map(|seat| {
            if PlayerId(seat as u16) == demon {
                frame_rosters(game, frame_of(demon))
            } else {
                occupied_cell(cells, seat, roster)
            }
        })
        .collect()
}

fn occupied_cell(cells: &CellPartition, seat: usize, roster: usize) -> BitSet {
    let cell = cells.cell_id[seat][roster];
    cells.members[seat][cell.0 as usize].clone()
}

fn frame_rosters(game: &StaticGame, frame: PlayerId) -> BitSet {
    let ids = game
        .demon_of
        .iter()
        .enumerate()
        .filter(|(_, demon)| **demon == frame)
        .map(|(index, _)| RosterId(index as u32));
    BitSet::from_ids(game.demon_of.len(), ids)
}

fn level0_votes(game: &StaticGame, roster: usize) -> Vec<PlayerMask> {
    let demon = game.demon_of[roster];
    let frame = frame_of(demon);
    (0..3)
        .map(|seat| {
            if PlayerId(seat as u16) == demon {
                singleton(frame)
            } else {
                singleton(demon)
            }
        })
        .collect()
}

fn respond_votes(game: &StaticGame, roster: usize) -> Vec<PlayerMask> {
    let demon = game.demon_of[roster];
    (0..3)
        .map(|seat| {
            if PlayerId(seat as u16) == demon {
                singleton(frame_of(demon))
            } else {
                PlayerMask(0)
            }
        })
        .collect()
}

fn frame_of(demon: PlayerId) -> PlayerId {
    (0..3)
        .map(|seat| PlayerId(seat as u16))
        .find(|player| *player != demon)
        .unwrap()
}

fn lowest_good(game: &StaticGame, roster: usize) -> PlayerId {
    game.align_of[roster]
        .iter()
        .enumerate()
        .find(|(_, alignment)| **alignment == Alignment::Good)
        .map(|(seat, _)| PlayerId(seat as u16))
        .unwrap()
}

fn singleton(player: PlayerId) -> PlayerMask {
    let mut mask = PlayerMask(0);
    mask.insert(player);
    mask
}

fn mask(seats: &[u16]) -> PlayerMask {
    let mut mask = PlayerMask(0);
    for seat in seats {
        mask.insert(PlayerId(*seat));
    }
    mask
}

fn finished_view() -> WorkingView {
    WorkingView {
        prefix: sim::Transcript::default(),
        silent_run: 0,
        tail_established: true,
        sets: Vec::new(),
    }
}

fn ctx<'a>(
    game: &'a StaticGame,
    cells: &'a CellPartition,
    table: &'a CellTable,
    view: &'a WorkingView,
    me: PlayerId,
    cell: CellId,
) -> QueryCtx<'a> {
    QueryCtx {
        game,
        cells,
        table,
        view,
        me,
        cell,
    }
}

fn certain_demon(demon: PlayerId) -> (StaticGame, CellPartition, CellTable) {
    let mut align = vec![Alignment::Good; 3];
    align[demon.0 as usize] = Alignment::Evil;
    let game = StaticGame {
        characters: vec![character(1)],
        rosters: vec![Roster(vec![CharacterId(0); 3])],
        char_of: vec![vec![CharacterId(0); 3]],
        align_of: vec![align],
        demon_of: vec![demon],
        good_count: vec![2],
        evil_count: vec![1],
    };
    let members = BitSet::from_ids(1, [RosterId(0)]);
    let mut observations = vec![obs(None); 3];
    observations[demon.0 as usize] = obs(Some(demon));
    let cells = CellPartition {
        cell_id: vec![vec![CellId(0)]; 3],
        members: vec![vec![members]; 3],
        cell_obs: observations
            .into_iter()
            .map(|observation| vec![observation])
            .collect(),
    };
    let table = CellTable::from_weights(&vec![vec![1.0]; 3]);
    (game, cells, table)
}

fn character(width: usize) -> Character {
    Character {
        name: "X".to_string(),
        alignment: Alignment::Good,
        demon: false,
        predicate: BitSet::from_ids(width, Vec::<RosterId>::new()),
    }
}

fn obs(demon: Option<PlayerId>) -> Observation {
    Observation {
        character: CharacterId(0),
        predicate_holds: false,
        demon_player: demon,
    }
}

fn two_demon_hedge() -> (StaticGame, CellPartition, CellTable) {
    let game = StaticGame {
        characters: vec![character(3)],
        rosters: vec![Roster(vec![CharacterId(0); 5]); 3],
        char_of: vec![vec![CharacterId(0); 5]; 3],
        align_of: vec![
            vec![
                Alignment::Good,
                Alignment::Evil,
                Alignment::Good,
                Alignment::Evil,
                Alignment::Good,
            ],
            vec![
                Alignment::Good,
                Alignment::Good,
                Alignment::Evil,
                Alignment::Evil,
                Alignment::Good,
            ],
            vec![
                Alignment::Good,
                Alignment::Good,
                Alignment::Good,
                Alignment::Evil,
                Alignment::Evil,
            ],
        ],
        demon_of: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
        good_count: Vec::new(),
        evil_count: Vec::new(),
    };
    let cells = CellPartition {
        cell_id: vec![
            vec![CellId(0), CellId(0), CellId(0)],
            vec![CellId(0), CellId(1), CellId(0)],
            vec![CellId(0), CellId(1), CellId(1)],
            vec![CellId(0), CellId(0), CellId(0)],
            vec![CellId(0), CellId(1), CellId(0)],
        ],
        members: vec![
            vec![BitSet::from_ids(3, [RosterId(0), RosterId(1)])],
            vec![
                BitSet::from_ids(3, [RosterId(2)]),
                BitSet::from_ids(3, [RosterId(1)]),
            ],
            vec![
                BitSet::from_ids(3, [RosterId(0)]),
                BitSet::from_ids(3, [RosterId(2)]),
            ],
            vec![BitSet::from_ids(3, [RosterId(2)])],
            vec![
                BitSet::from_ids(3, [RosterId(0)]),
                BitSet::from_ids(3, [RosterId(1)]),
            ],
        ],
        cell_obs: vec![
            vec![obs(None)],
            vec![obs(Some(PlayerId(1))), obs(None)],
            vec![obs(None), obs(Some(PlayerId(2)))],
            vec![obs(Some(PlayerId(3)))],
            vec![obs(None), obs(None)],
        ],
    };
    let table = CellTable::from_weights(&[
        vec![0.5, 0.5, 0.0],
        vec![0.0, 1.0, 1.0],
        vec![1.0, 0.0, 1.0],
        vec![0.0, 0.0, 1.0],
        vec![1.0, 1.0, 0.0],
    ]);
    (game, cells, table)
}

#[test]
fn deceive_evil_claims_a_good_seat_that_misses_the_roster_and_never_votes_the_demon() {
    let game = six();
    let cells = partition(&game);
    let policy = Level0::Deceive;
    for roster in 0..game.rosters.len() {
        let demon = game.demon_of[roster];
        let (done, pool) = play_roster(
            &game,
            roster,
            &[&policy, &policy, &policy],
            &[0, 0, 0],
            &policy,
            8,
        );
        let mut said = vec![None; 3];
        for statement in &done.prefix.0 {
            if let Statement::Said { player, message } = *statement {
                said[player.0 as usize] = Some(pool.get(message).clone());
            }
        }
        for seat in 0..3usize {
            let message = said[seat].as_ref().expect("every seat speaks once");
            let truth = occupied_cell(&cells, seat, roster);
            if PlayerId(seat as u16) == demon {
                assert_ne!(message, &truth, "roster {roster}");
                assert!(
                    !message.contains(RosterId(roster as u32)),
                    "the lie excludes the true roster, roster {roster}"
                );
                assert!(message.count() > 0, "roster {roster}");
                assert!(!done.votes[seat].contains(demon), "roster {roster}");
            } else {
                assert_eq!(message, &truth, "roster {roster} seat {seat}");
            }
        }
    }
}

#[test]
fn deceive_evil_is_executed_by_deceive_goods_on_the_six_roster_game() {
    let game = six();
    let policy = Level0::Deceive;
    for roster in 0..game.rosters.len() {
        let (done, _) = play_roster(
            &game,
            roster,
            &[&policy, &policy, &policy],
            &[0, 0, 0],
            &policy,
            8,
        );
        assert_eq!(done.executed, Some(game.demon_of[roster]), "roster {roster}");
        assert_eq!(done.score, 1.0, "roster {roster}");
    }
}

#[test]
#[ignore = "slow: about 100 s in a debug build; run with --ignored"]
fn level1_over_deceive_beats_a_deceive_demon_where_level1_over_broadcast_abstains() {
    let game = six();
    let deceive = Level0::Deceive;
    let over_deceive = LevelK::over(1, Level0::Deceive);
    let over_broadcast = LevelK::new(1);
    // Rosters 4 and 5 are left out: both searches abstain there, and they are slow.
    for roster in 0..4 {
        let demon = game.demon_of[roster];
        let wise = policies_by_demon(demon, &deceive, &over_deceive);
        let (done, _) = play_roster(&game, roster, &wise, &[1, 1, 1], &deceive, 8);
        assert_eq!(done.executed, Some(demon), "roster {roster}");
        assert_eq!(done.score, 1.0, "roster {roster}");
        let naive = policies_by_demon(demon, &deceive, &over_broadcast);
        let (done, _) = play_roster(&game, roster, &naive, &[1, 1, 1], &deceive, 8);
        assert_eq!(done.executed, None, "roster {roster}");
        assert_eq!(done.score, 0.5, "roster {roster}");
    }
}

#[test]
fn bayes_goods_execute_the_demon_against_cover_broadcast_and_silent_evil() {
    let game = six();
    let evils: [(&str, &dyn Policy); 3] = [
        ("cover", &Cover),
        ("broadcast", &Level0::BroadcastCell),
        ("silent", &Level0::Silent),
    ];
    for (name, evil) in evils {
        for roster in 0..game.rosters.len() {
            let demon = game.demon_of[roster];
            let policies = policies_by_demon(demon, evil, &Bayes);
            let (done, _) = play_roster(
                &game,
                roster,
                &policies,
                &[0, 0, 0],
                &Level0::BroadcastCell,
                8,
            );
            assert_eq!(done.executed, Some(demon), "{name} roster {roster}");
            assert_eq!(done.score, 1.0, "{name} roster {roster}");
        }
    }
}

#[test]
fn bayes_evil_waits_then_makes_one_good_shaped_claim_that_misses_the_roster() {
    let game = six();
    for roster in 0..game.rosters.len() {
        let demon = game.demon_of[roster];
        let (done, pool) = play_roster(
            &game,
            roster,
            &[&Bayes, &Bayes, &Bayes],
            &[0, 0, 0],
            &Level0::BroadcastCell,
            8,
        );
        let lines: Vec<_> = done
            .prefix
            .0
            .iter()
            .filter_map(|s| match *s {
                Statement::Said { player, message } if player == demon => Some(message),
                _ => None,
            })
            .collect();
        assert_eq!(lines.len(), 1, "roster {roster}: the demon speaks once");
        let claim = pool.get(lines[0]);
        assert!(claim.count() > 0, "roster {roster}");
        assert!(!claim.contains(RosterId(roster as u32)), "roster {roster}");
        let first = done.prefix.0.first().expect("someone spoke");
        assert!(
            !matches!(first, Statement::Said { player, .. } if *player == demon),
            "roster {roster}: the demon does not speak first"
        );
    }
}

#[test]
fn bayes_evil_search_beats_the_overlap_rule_against_bayes_goods() {
    // The earlier rule (claim whatever overlaps the most broadcasts) averaged 2/3
    // here. Scoring each claim by the expected final score does better for Evil.
    let game = six();
    let mut total = 0.0;
    for roster in 0..game.rosters.len() {
        let (done, _) = play_roster(
            &game,
            roster,
            &[&Bayes, &Bayes, &Bayes],
            &[0, 0, 0],
            &Level0::BroadcastCell,
            8,
        );
        total += done.score;
    }
    assert!(total / 6.0 < 2.0 / 3.0 - 1e-9, "mean {}", total / 6.0);
}

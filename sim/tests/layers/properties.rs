//! Seeded plays. The seed is part of every failure message.

use sim::{
    batch, check_talk, enumerate_injections, is_banned, partition, play, replay, terminal_score,
    try_from_rows, Alignment, CharacterId, CharacterSpec, PlayerId, PlayerMask, PredicateFormula,
    ReplayTo, Roster, RosterId, SetPool, TalkAction,
};

use crate::common::{
    assert_close, living_after, oracle, seats_for, six, six_character_specs, six_roster_rows,
    uniform_weights, Lcg, PlayScript, RoundScript, ScriptPolicy,
};

const SEEDS: std::ops::RangeInclusive<u64> = 1..=12;

#[test]
fn generated_draw_queues_match_the_contract() {
    for seed in SEEDS {
        let mut rng = Lcg::new(seed);
        let script = random_script(&mut rng);
        let mut saw_roster = false;
        let mut speaking = 0usize;
        for value_index in 0..script.draw_values().len() {
            if !saw_roster {
                assert!(
                    script.draw_values()[value_index] < 6,
                    "seed {seed}: roster index"
                );
                saw_roster = true;
                continue;
            }
            while speaking < script.rounds.len()
                && script.rounds[speaking]
                    .submissions
                    .iter()
                    .all(|action| matches!(action, TalkAction::Silence))
            {
                speaking += 1;
            }
            let speakers = script.rounds[speaking]
                .submissions
                .iter()
                .filter(|action| matches!(action, TalkAction::Say(_)))
                .count();
            assert!(
                script.draw_values()[value_index] < speakers,
                "seed {seed}: speaker index"
            );
            speaking += 1;
        }
        assert_eq!(script.draw_values().len(), 1 + speaking_rounds(&script));
    }
}

fn speaking_rounds(script: &PlayScript) -> usize {
    script
        .rounds
        .iter()
        .filter(|round| {
            round
                .submissions
                .iter()
                .any(|action| matches!(action, TalkAction::Say(_)))
        })
        .count()
}

fn random_script(rng: &mut Lcg) -> PlayScript {
    let roster_index = rng.below(6);
    let mut rounds = Vec::new();
    for _ in 0..rng.below(3) {
        let mut submissions = vec![TalkAction::Silence; 3];
        if rng.below(2) == 0 {
            let speaker = rng.below(3);
            submissions[speaker] = TalkAction::Say(sim::SetId(rng.below(4) as u32));
        }
        let speakers = submissions
            .iter()
            .filter(|action| matches!(action, TalkAction::Say(_)))
            .count();
        rounds.push(RoundScript {
            submissions,
            speaker: if speakers == 0 {
                0
            } else {
                rng.below(speakers)
            },
        });
    }
    let votes: Vec<PlayerMask> = (0..3)
        .map(|_| {
            let mut mask = PlayerMask(0);
            for seat in 0..3 {
                if rng.below(2) == 0 {
                    mask.insert(PlayerId(seat));
                }
            }
            mask
        })
        .collect();
    let game = six();
    let executed = oracle::execution(&votes, 3);
    let demon = game.demon_of[roster_index];
    let murder = if executed == Some(demon) {
        PlayerId(0)
    } else {
        let mut alive = PlayerMask::full(3);
        if let Some(player) = executed {
            alive.remove(player);
        }
        let choices: Vec<PlayerId> = (0..3)
            .map(PlayerId)
            .filter(|player| alive.contains(*player))
            .collect();
        choices[rng.below(choices.len())]
    };
    PlayScript {
        roster_index,
        rounds,
        votes,
        murder,
    }
}

#[test]
fn completed_plays_match_the_score_oracle_and_replay() {
    let game = six();
    for seed in SEEDS {
        let mut rng = Lcg::new(seed.wrapping_mul(17).wrapping_add(3));
        let script = silence_with_random_end(&mut rng);
        let cells_before = partition(&game);
        let policy = ScriptPolicy { script: &script };
        let seats = seats_for(&policy, 3, 0, 0);
        let mut pool = SetPool::new();
        let mut draw = script.draw();
        let run = play(&game, &mut pool, &seats, &mut draw, 8)
            .unwrap_or_else(|err| panic!("seed {seed}: {err:?}"));
        let sim::Run::Completed(done) = run else {
            panic!("seed {seed}: all-silence script should complete");
        };
        assert_eq!(
            done.roster,
            RosterId(script.roster_index as u32),
            "seed {seed}"
        );
        assert!(done.prefix.0.is_empty(), "seed {seed}");
        assert_ne!(done.alive.0, 0, "seed {seed}: someone remains");
        let demon = game.demon_of[done.roster.0 as usize];
        if done.executed == Some(demon) {
            assert_eq!(done.murdered, None, "seed {seed}");
            assert_eq!(done.score, 1.0, "seed {seed}");
        } else {
            assert!(done.murdered.is_some(), "seed {seed}");
            assert_ne!(done.murdered, done.executed, "seed {seed}");
        }
        assert_eq!(
            done.alive,
            living_after(3, done.executed, done.murdered),
            "seed {seed}"
        );
        let expected = oracle::terminal(&game, done.roster, done.executed, done.murdered)
            .unwrap_or_else(|err| panic!("seed {seed}: {err:?}"));
        assert_close(done.score, expected, &format!("seed {seed} score"));
        let scored = terminal_score(&game, done.roster, done.executed, done.murdered)
            .unwrap_or_else(|err| panic!("seed {seed}: {err:?}"));
        assert_close(scored, expected, &format!("seed {seed} terminal_score"));
        assert_eq!(
            done.utilities,
            oracle::utilities(&game, done.roster, done.score),
            "seed {seed}"
        );
        assert_eq!(
            sim::execution_result(&done.votes, 3),
            done.executed,
            "seed {seed}"
        );
        for player in 0..3 {
            assert!(check_talk(&done.prefix, PlayerId(player), TalkAction::Silence).is_ok());
            for action in done.round_log.iter().flatten() {
                if let TalkAction::Say(message) = action {
                    let banned = is_banned(&done.prefix, PlayerId(player), *message);
                    let legal = check_talk(&done.prefix, PlayerId(player), *action);
                    if banned {
                        assert!(legal.is_err(), "seed {seed}");
                    } else {
                        assert!(legal.is_ok(), "seed {seed}");
                    }
                }
            }
        }
        let cells_after = partition(&game);
        assert_eq!(cells_before.members, cells_after.members, "seed {seed}");
        let replayed = replay(
            &game,
            &cells_after,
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
            assert_eq!(
                done.agents[0]
                    .table
                    .log_weight(PlayerId(0), RosterId(roster)),
                replayed.log_weight(PlayerId(0), RosterId(roster)),
                "seed {seed} roster {roster}"
            );
        }
        let _ = uniform_weights(&cells_after);
    }
}

fn silence_with_random_end(rng: &mut Lcg) -> PlayScript {
    let roster_index = rng.below(6);
    let game = six();
    let votes: Vec<PlayerMask> = (0..3)
        .map(|_| {
            let mut mask = PlayerMask(0);
            for seat in 0..3 {
                if rng.below(2) == 1 {
                    mask.insert(PlayerId(seat));
                }
            }
            mask
        })
        .collect();
    let executed = oracle::execution(&votes, 3);
    let demon = game.demon_of[roster_index];
    let murder = if executed == Some(demon) {
        PlayerId((rng.below(3)) as u16)
    } else {
        let mut alive = PlayerMask::full(3);
        if let Some(player) = executed {
            alive.remove(player);
        }
        let choices: Vec<_> = (0..3)
            .map(PlayerId)
            .filter(|player| alive.contains(*player))
            .collect();
        choices[rng.below(choices.len())]
    };
    PlayScript {
        roster_index,
        rounds: vec![RoundScript {
            submissions: vec![TalkAction::Silence; 3],
            speaker: 0,
        }],
        votes,
        murder,
    }
}

#[test]
fn enumerated_games_keep_one_demon_and_a_good_majority() {
    let loaded = enumerate_injections(3, six_character_specs()).expect("six");
    assert_roster_invariants(&loaded);
    let from_rows = try_from_rows(six_character_specs(), six_roster_rows()).expect("rows");
    assert_roster_invariants(&from_rows);
    let mut names: Vec<Vec<String>> = (0..loaded.rosters.len())
        .map(|roster| {
            loaded.rosters[roster]
                .0
                .iter()
                .map(|id| loaded.characters[id.0 as usize].name.clone())
                .collect()
        })
        .collect();
    names.sort();
    let mut oracle_rows = injection_names(&["D", "X", "Y"]);
    oracle_rows.sort();
    assert_eq!(names, oracle_rows);
}

fn assert_roster_invariants(game: &sim::StaticGame) {
    assert!(game.rosters.len() >= 1);
    for (index, roster) in game.rosters.iter().enumerate() {
        let mut seen = std::collections::BTreeSet::new();
        let mut demons = 0;
        let mut good = 0;
        let mut evil = 0;
        for id in &roster.0 {
            assert!(seen.insert(id.0), "roster {index} repeats {}", id.0);
            let character = &game.characters[id.0 as usize];
            if character.demon {
                demons += 1;
                assert_eq!(character.alignment, Alignment::Evil);
            }
            match character.alignment {
                Alignment::Good => good += 1,
                Alignment::Evil => evil += 1,
            }
        }
        assert_eq!(demons, 1, "roster {index}");
        assert!(good >= evil, "roster {index}");
        assert_eq!(game.demon_of[index].0 as usize, {
            roster
                .0
                .iter()
                .position(|id| game.characters[id.0 as usize].demon)
                .unwrap()
        });
        assert_eq!(game.good_count[index], good);
        assert_eq!(game.evil_count[index], evil);
    }
}

fn injection_names(names: &[&str]) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut used = vec![false; names.len()];
    let mut current = Vec::new();
    fn walk(
        names: &[&str],
        used: &mut [bool],
        current: &mut Vec<String>,
        rows: &mut Vec<Vec<String>>,
    ) {
        if current.len() == names.len() {
            rows.push(current.clone());
            return;
        }
        for (index, name) in names.iter().enumerate() {
            if used[index] {
                continue;
            }
            used[index] = true;
            current.push((*name).to_string());
            walk(names, used, current, rows);
            current.pop();
            used[index] = false;
        }
    }
    walk(names, &mut used, &mut current, &mut rows);
    rows
}

#[test]
fn batch_plays_share_neither_pool_nor_table() {
    let game = six();
    let script = PlayScript {
        roster_index: 0,
        rounds: vec![RoundScript {
            submissions: vec![TalkAction::Silence; 3],
            speaker: 0,
        }],
        votes: vec![PlayerMask(1); 3],
        murder: PlayerId(1),
    };
    let policy = ScriptPolicy { script: &script };
    let seats = seats_for(&policy, 3, 0, 0);
    let mut pool = SetPool::new();
    let marker = pool.intern(sim::BitSet::from_ids(6, [RosterId(0)]));
    let len = pool.len();
    let mut draw = sim::ScriptedDraw::new(vec![0, 1]);
    let summaries = batch(&game, &pool, &seats, &mut draw, 2, 8).expect("batch");
    assert_eq!(pool.len(), len);
    assert_eq!(pool.get(marker).contains(RosterId(0)), true);
    assert_eq!(summaries.len(), 2);
    assert!(!summaries[0].capped);
    assert!(!summaries[1].capped);
    assert_eq!(summaries[0].prefix_len, 0);
    assert_eq!(summaries[1].prefix_len, 0);
    assert_eq!(summaries[0].score, Some(1.0));
    assert_eq!(summaries[1].score, Some(1.0));
    assert_eq!(summaries[0].executed, Some(PlayerId(0)));
    assert_eq!(summaries[1].executed, Some(PlayerId(0)));

    let mut capped_draw = sim::ScriptedDraw::new(vec![3, 4]);
    let capped = batch(&game, &pool, &seats, &mut capped_draw, 2, 0).expect("cap");
    assert!(capped
        .iter()
        .all(|summary| summary.capped && summary.score.is_none()));
    assert!(capped.iter().all(|summary| summary.prefix_len == 0));
    assert!(capped.iter().all(|summary| summary.executed.is_none()));
}

#[test]
fn try_from_rows_rejects_a_generated_short_table() {
    let specs = vec![
        CharacterSpec {
            name: "D".to_string(),
            alignment: Alignment::Evil,
            demon: true,
            predicate: PredicateFormula::True,
        },
        CharacterSpec {
            name: "X".to_string(),
            alignment: Alignment::Good,
            demon: false,
            predicate: PredicateFormula::True,
        },
    ];
    let err = try_from_rows(specs, vec![Roster(vec![CharacterId(0), CharacterId(1)])])
        .expect_err("short");
    assert!(matches!(err, sim::GameError::TooFewPlayers { n: 2 }));
}

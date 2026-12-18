//! Broadcasts, bans, the run record, tally, murder, and score.

use sim::{
    check_talk, execution_result, is_banned, play, resolve_broadcast, terminal_score, utilities,
    Draw, PlayError, PlayerId, PlayerMask, ScriptedDraw, SeatSpec, SetId, SetPool, Statement,
    TalkAction, Transcript,
};

use crate::common::{
    all_silence, assert_close, four_seat, living_after, mask_of, oracle, run_script, run_summary,
    six, view_snapshot, PlayScript, RecordingPolicy, RoundScript, ScriptPolicy,
};

const STAGE_CAP: u32 = 8;

#[test]
fn working_view_snapshot_reads_prefix_run_and_tail() {
    let view = sim::WorkingView {
        prefix: Transcript(vec![Statement::Silence]),
        silent_run: 2,
        tail_established: true,
        sets: Vec::new(),
    };
    assert_eq!(view_snapshot(&view), (1, 2, true));
}

#[test]
fn pure_statement_likelihood_is_one_over_the_speaker_count() {
    let said = vec![
        TalkAction::Say(SetId(1)),
        TalkAction::Say(SetId(1)),
        TalkAction::Silence,
    ];
    let broadcast = Statement::Said {
        player: PlayerId(0),
        message: SetId(1),
    };
    assert_eq!(oracle::statement_likelihood(&said, &broadcast), Some(0.5));
    assert_eq!(
        oracle::statement_likelihood(&said, &Statement::Silence),
        None
    );
    let quiet = vec![TalkAction::Silence; 3];
    assert_eq!(
        oracle::statement_likelihood(&quiet, &Statement::Silence),
        Some(1.0)
    );
    let missed = Statement::Said {
        player: PlayerId(2),
        message: SetId(1),
    };
    assert_eq!(oracle::statement_likelihood(&said, &missed), None);
}

#[test]
fn resolve_broadcast_picks_the_speaker_in_player_order() {
    let silence = vec![
        TalkAction::Silence,
        TalkAction::Silence,
        TalkAction::Silence,
    ];
    assert_eq!(
        resolve_broadcast(&silence, 99).expect("silence ignores the index"),
        Statement::Silence
    );
    let submissions = vec![
        TalkAction::Say(SetId(4)),
        TalkAction::Silence,
        TalkAction::Say(SetId(7)),
    ];
    assert_eq!(
        resolve_broadcast(&submissions, 0).expect("first speaker"),
        Statement::Said {
            player: PlayerId(0),
            message: SetId(4),
        }
    );
    assert_eq!(
        resolve_broadcast(&submissions, 1).expect("second speaker"),
        Statement::Said {
            player: PlayerId(2),
            message: SetId(7),
        }
    );
    let err = resolve_broadcast(&submissions, 2).expect_err("index");
    assert_eq!(
        err,
        PlayError::BadSpeakerIndex {
            speaker_index: 2,
            speaker_count: 2,
        }
    );
}

#[test]
fn bans_follow_the_prefix_and_leave_undrawn_submissions_legal() {
    let prefix = Transcript(vec![
        Statement::Silence,
        Statement::Said {
            player: PlayerId(0),
            message: SetId(3),
        },
    ]);
    assert!(is_banned(&prefix, PlayerId(0), SetId(3)));
    assert!(!is_banned(&prefix, PlayerId(0), SetId(4)));
    assert!(!is_banned(&prefix, PlayerId(1), SetId(3)));
    assert!(check_talk(&prefix, PlayerId(0), TalkAction::Silence).is_ok());
    assert!(check_talk(&prefix, PlayerId(1), TalkAction::Say(SetId(3))).is_ok());
    assert!(check_talk(&prefix, PlayerId(0), TalkAction::Say(SetId(9))).is_ok());
    let err = check_talk(&prefix, PlayerId(0), TalkAction::Say(SetId(3))).expect_err("banned");
    assert_eq!(
        err,
        PlayError::IllegalTalk {
            player: PlayerId(0),
            action: TalkAction::Say(SetId(3)),
        }
    );
}

#[test]
fn execution_thresholds_are_half_and_a_strict_plurality() {
    let vote = |seats: &[u16]| mask_of(seats);
    let three = [vote(&[0]), vote(&[0]), vote(&[0])];
    assert_eq!(execution_result(&three, 3), Some(PlayerId(0)));
    assert_eq!(oracle::execution(&three, 3), Some(PlayerId(0)));

    let plurality = [vote(&[0]), vote(&[0]), vote(&[1])];
    assert_eq!(execution_result(&plurality, 3), Some(PlayerId(0)));

    let tie = [vote(&[0]), vote(&[1]), vote(&[2])];
    assert_eq!(execution_result(&tie, 3), None);

    let below_half = [vote(&[0]), vote(&[0]), vote(&[]), vote(&[]), vote(&[])];
    assert_eq!(execution_result(&below_half, 5), None);
    assert_ne!(execution_result(&below_half, 5), Some(PlayerId(0)));

    let five = [vote(&[1]), vote(&[1]), vote(&[1]), vote(&[0]), vote(&[])];
    assert_eq!(execution_result(&five, 5), Some(PlayerId(1)));

    let four = [vote(&[2]), vote(&[2]), vote(&[0]), vote(&[])];
    assert_eq!(execution_result(&four, 4), Some(PlayerId(2)));
    let four_tie = [vote(&[0]), vote(&[0]), vote(&[1]), vote(&[1])];
    assert_eq!(execution_result(&four_tie, 4), None);

    let empty = [PlayerMask(0), PlayerMask(0), PlayerMask(0)];
    assert_eq!(execution_result(&empty, 3), None);
}

#[test]
fn terminal_score_splits_demon_execution_from_the_proportion_and_from_a_tie() {
    let four = four_seat();
    let score = terminal_score(&four, sim::RosterId(0), Some(PlayerId(0)), None).expect("demon");
    assert_eq!(score, 1.0);
    let proportion = living_good_proportion(&four, 0, Some(PlayerId(0)), None);
    assert_close(
        proportion,
        2.0 / 3.0,
        "living good after executing only the demon",
    );
    assert_ne!(score, proportion);

    let changed = terminal_score(
        &four,
        sim::RosterId(0),
        Some(PlayerId(2)),
        Some(PlayerId(0)),
    )
    .expect("murder the demon after a good execution");
    assert_eq!(changed, 0.5);

    let six = six();
    let evil_majority =
        terminal_score(&six, sim::RosterId(3), Some(PlayerId(0)), Some(PlayerId(1)))
            .expect("both goods die");
    assert_eq!(evil_majority, 0.0);
    let tie = terminal_score(&six, sim::RosterId(3), None, Some(PlayerId(0))).expect("tie");
    assert_eq!(tie, 0.5);

    let paid = utilities(&six, sim::RosterId(3), 0.5);
    assert_eq!(paid, oracle::utilities(&six, sim::RosterId(3), 0.5));
    assert_close(paid[0], 0.5, "good");
    assert_close(paid[2], 0.5, "evil");

    let early = terminal_score(
        &four,
        sim::RosterId(0),
        Some(PlayerId(0)),
        Some(PlayerId(1)),
    );
    assert!(matches!(
        early,
        Err(sim::ScoreError::MurderAfterDemonExecution { .. })
    ));
    let missing = terminal_score(&six, sim::RosterId(3), Some(PlayerId(0)), None);
    assert!(matches!(
        missing,
        Err(sim::ScoreError::MissingMurder { .. })
    ));
    let same = terminal_score(&six, sim::RosterId(3), Some(PlayerId(0)), Some(PlayerId(0)));
    assert!(matches!(
        same,
        Err(sim::ScoreError::IllegalMurderTarget { .. })
    ));
}

fn living_good_proportion(
    game: &sim::StaticGame,
    roster: usize,
    executed: Option<PlayerId>,
    murdered: Option<PlayerId>,
) -> f64 {
    let mut good = 0.0;
    let mut alive = 0.0;
    for (seat, alignment) in game.align_of[roster].iter().enumerate() {
        let player = PlayerId(seat as u16);
        if executed == Some(player) || murdered == Some(player) {
            continue;
        }
        alive += 1.0;
        if *alignment == sim::Alignment::Good {
            good += 1.0;
        }
    }
    good / alive
}

#[test]
fn all_silence_completes_with_an_empty_prefix_and_the_silent_round_in_the_log() {
    let game = six();
    let script = all_silence(3, 0, PlayerId(0));
    let run = run_script(&game, &script, STAGE_CAP).expect("play");
    let sim::Run::Completed(play) = run else {
        panic!("all silence is completed, got {}", run_summary(&run));
    };
    assert!(
        play.prefix.0.is_empty(),
        "{}",
        run_summary(&sim::Run::Completed(play.clone()))
    );
    assert!(
        play.prefix
            .0
            .iter()
            .all(|statement| !matches!(statement, Statement::Silence)),
        "the tail is not a Silence entry"
    );
    assert_eq!(play.round_log, vec![vec![TalkAction::Silence; 3]]);
    assert_eq!(play.roster, sim::RosterId(0));
}

#[test]
fn stage_cap_zero_is_a_capped_empty_prefix() {
    let game = six();
    let script = all_silence(3, 0, PlayerId(0));
    let run = run_script(&game, &script, 0).expect("cap is not an error");
    let sim::Run::Capped(play) = run else {
        panic!("cap 0 is capped, got {}", run_summary(&run));
    };
    assert!(play.prefix.0.is_empty());
    assert_eq!(play.silent_run, 0);
    assert!(play.round_log.is_empty());
    assert_eq!(play.roster, sim::RosterId(0));
}

#[test]
fn an_intervening_silence_is_committed_when_a_later_round_speaks() {
    let game = six();
    let script = PlayScript {
        roster_index: 3,
        rounds: vec![
            RoundScript {
                submissions: vec![TalkAction::Silence; 3],
                speaker: 0,
            },
            RoundScript {
                submissions: vec![
                    TalkAction::Say(SetId(1)),
                    TalkAction::Silence,
                    TalkAction::Silence,
                ],
                speaker: 0,
            },
        ],
        votes: vec![mask_of(&[0]), mask_of(&[0]), mask_of(&[0])],
        murder: PlayerId(0),
    };
    let run = run_script(&game, &script, 2).expect("two stages");
    let prefix = match &run {
        sim::Run::Capped(play) => play.prefix.0.clone(),
        sim::Run::Completed(play) => play.prefix.0.clone(),
    };
    assert_eq!(
        prefix.first(),
        Some(&Statement::Silence),
        "{}",
        run_summary(&run)
    );
    assert!(
        prefix.iter().any(|statement| {
            matches!(
                statement,
                Statement::Said {
                    player: PlayerId(0),
                    message: SetId(1),
                }
            )
        }),
        "{}",
        run_summary(&run)
    );
}

#[test]
fn undrawn_submissions_stay_in_the_round_log_and_off_the_prefix() {
    let game = six();
    let script = PlayScript {
        roster_index: 3,
        rounds: vec![RoundScript {
            submissions: vec![
                TalkAction::Say(SetId(1)),
                TalkAction::Say(SetId(2)),
                TalkAction::Silence,
            ],
            speaker: 0,
        }],
        votes: vec![mask_of(&[2]); 3],
        murder: PlayerId(0),
    };
    let policy = ScriptPolicy { script: &script };
    let recorded = RecordingPolicy::new(policy);
    let seats = (0..3)
        .map(|_| SeatSpec {
            true_policy: &recorded,
            attributed_policy: &recorded,
            true_level: 0,
            attributes: 0,
        })
        .collect::<Vec<_>>();
    let mut pool = SetPool::new();
    let mut draw = script.draw();
    let run = play(&game, &mut pool, &seats, &mut draw, STAGE_CAP).expect("play");
    let sim::Run::Completed(play) = run else {
        panic!("{}", run_summary(&run));
    };
    assert_eq!(
        play.prefix.0,
        vec![Statement::Said {
            player: PlayerId(0),
            message: SetId(1),
        }]
    );
    assert_eq!(
        play.round_log[0],
        vec![
            TalkAction::Say(SetId(1)),
            TalkAction::Say(SetId(2)),
            TalkAction::Silence,
        ]
    );
    assert!(!is_banned(&play.prefix, PlayerId(1), SetId(2)));
    assert_eq!(play.executed, Some(PlayerId(2)));
    assert_eq!(play.murdered, None);
    assert_eq!(play.score, 1.0);
    assert_eq!(play.alive, living_after(3, Some(PlayerId(2)), None));
    assert_eq!(play.utilities, oracle::utilities(&game, play.roster, 1.0));
    let mut opening = [false; 3];
    for event in recorded.events() {
        match event {
            crate::common::ProbeEvent::Talk(seen) => {
                assert!(!seen.tail_established);
                assert!(seen.cell.0 < 64);
                assert!(seen.me.0 < 3);
                if seen.prefix_len == 0 {
                    assert_eq!(seen.silent_run, 0);
                    assert_eq!(
                        seen.action,
                        script.rounds[0].submissions[seen.me.0 as usize]
                    );
                    opening[seen.me.0 as usize] = true;
                }
            }
            crate::common::ProbeEvent::Vote(seen) => {
                assert!(seen.tail_established);
                assert_eq!(seen.ballot, mask_of(&[2]));
                assert!(seen.me.0 < 3);
                assert!(seen.cell.0 < 64);
            }
            crate::common::ProbeEvent::Murder(seen) => {
                panic!(
                    "demon execution does not ask for a murder: seat {} cell {} executed {:?} alive {:b} target {}",
                    seen.me.0,
                    seen.cell.0,
                    seen.executed,
                    seen.alive.0,
                    seen.target.0
                );
            }
        }
    }
    assert_eq!(opening, [true, true, true]);
    for agent in &play.agents {
        assert_eq!(agent.me.0 < 3, true);
        assert_eq!(agent.true_level, 0);
        assert_eq!(agent.attributes, 0);
    }
}

#[test]
fn executing_the_demon_on_four_seat_scores_one_and_skips_murder() {
    let game = four_seat();
    let mut script = all_silence(4, 0, PlayerId(1));
    script.votes = vec![mask_of(&[0]); 4];
    let run = run_script(&game, &script, STAGE_CAP).expect("play");
    let sim::Run::Completed(play) = run else {
        panic!("{}", run_summary(&run));
    };
    assert_eq!(play.executed, Some(PlayerId(0)));
    assert_eq!(play.murdered, None);
    assert_eq!(play.score, 1.0);
    assert_eq!(play.alive, living_after(4, Some(PlayerId(0)), None));
    assert_eq!(play.alive.count(), 3);
    assert_eq!(play.utilities, oracle::utilities(&game, play.roster, 1.0));
}

#[test]
fn three_player_scores_zero_and_one_half() {
    let game = six();
    let mut wipe = all_silence(3, 3, PlayerId(1));
    wipe.votes = vec![mask_of(&[0]); 3];
    let run = run_script(&game, &wipe, STAGE_CAP).expect("wipe");
    let sim::Run::Completed(play) = run else {
        panic!("{}", run_summary(&run));
    };
    assert_eq!(play.executed, Some(PlayerId(0)));
    assert_eq!(play.murdered, Some(PlayerId(1)));
    assert_eq!(play.score, 0.0);
    assert_eq!(
        play.alive,
        living_after(3, Some(PlayerId(0)), Some(PlayerId(1)))
    );

    let mut tie = all_silence(3, 3, PlayerId(0));
    tie.votes = vec![PlayerMask(0); 3];
    let run = run_script(&game, &tie, STAGE_CAP).expect("tie");
    let sim::Run::Completed(play) = run else {
        panic!("{}", run_summary(&run));
    };
    assert_eq!(play.executed, None);
    assert_eq!(play.murdered, Some(PlayerId(0)));
    assert_eq!(play.score, 0.5);
    assert_eq!(
        play.utilities,
        vec![
            oracle::utilities(&game, play.roster, 0.5)[0],
            oracle::utilities(&game, play.roster, 0.5)[1],
            oracle::utilities(&game, play.roster, 0.5)[2],
        ]
    );
}

#[test]
fn repeating_a_published_set_is_an_illegal_talk() {
    let game = six();
    let script = PlayScript {
        roster_index: 0,
        rounds: vec![
            RoundScript {
                submissions: vec![
                    TalkAction::Say(SetId(1)),
                    TalkAction::Silence,
                    TalkAction::Silence,
                ],
                speaker: 0,
            },
            RoundScript {
                submissions: vec![
                    TalkAction::Say(SetId(1)),
                    TalkAction::Silence,
                    TalkAction::Silence,
                ],
                speaker: 0,
            },
        ],
        votes: vec![PlayerMask(0); 3],
        murder: PlayerId(0),
    };
    let err = run_script(&game, &script, STAGE_CAP).expect_err("banned on the second round");
    assert_eq!(
        err,
        PlayError::IllegalTalk {
            player: PlayerId(0),
            action: TalkAction::Say(SetId(1)),
        }
    );
}

#[test]
fn an_approval_bit_past_n_and_a_dead_murder_target_are_errors() {
    let game = six();
    let high = PlayScript {
        roster_index: 0,
        rounds: vec![RoundScript {
            submissions: vec![TalkAction::Silence; 3],
            speaker: 0,
        }],
        votes: vec![PlayerMask(1 << 3), PlayerMask(0), PlayerMask(0)],
        murder: PlayerId(0),
    };
    let err = run_script(&game, &high, STAGE_CAP).expect_err("vote");
    assert!(matches!(
        err,
        PlayError::IllegalVote {
            player: PlayerId(0),
            ..
        }
    ));

    let dead = PlayScript {
        roster_index: 3,
        rounds: vec![RoundScript {
            submissions: vec![TalkAction::Silence; 3],
            speaker: 0,
        }],
        votes: vec![mask_of(&[0]); 3],
        murder: PlayerId(0),
    };
    let err = run_script(&game, &dead, STAGE_CAP).expect_err("murder");
    assert_eq!(
        err,
        PlayError::IllegalMurder {
            player: PlayerId(2),
            target: PlayerId(0),
        }
    );
}

#[test]
fn a_short_seat_list_is_a_player_count_mismatch() {
    let game = six();
    let script = all_silence(3, 0, PlayerId(0));
    let policy = ScriptPolicy { script: &script };
    let seats = [SeatSpec {
        true_policy: &policy,
        attributed_policy: &policy,
        true_level: 0,
        attributes: 0,
    }];
    let mut pool = SetPool::new();
    let mut draw = script.draw();
    let err = play(&game, &mut pool, &seats, &mut draw, STAGE_CAP).expect_err("seats");
    assert_eq!(
        err,
        PlayError::PlayerCountMismatch {
            expected: 3,
            got: 1,
        }
    );
}

#[test]
#[should_panic(expected = "scripted draw exhausted")]
fn a_speaking_round_without_a_queued_draw_panics() {
    let game = six();
    let script = PlayScript {
        roster_index: 1,
        rounds: vec![RoundScript {
            submissions: vec![
                TalkAction::Say(SetId(0)),
                TalkAction::Silence,
                TalkAction::Silence,
            ],
            speaker: 0,
        }],
        votes: vec![PlayerMask(0); 3],
        murder: PlayerId(0),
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
    let mut draw = ScriptedDraw::new(vec![1]);
    let _ = play(&game, &mut pool, &seats, &mut draw, STAGE_CAP);
}

#[test]
fn all_silence_consumes_only_the_roster_draw() {
    let game = six();
    let script = all_silence(3, 4, PlayerId(1));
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
    let mut draw = ScriptedDraw::new(vec![4]);
    let run = play(&game, &mut pool, &seats, &mut draw, STAGE_CAP).expect("play");
    assert!(
        matches!(run, sim::Run::Completed(_)),
        "{}",
        run_summary(&run)
    );
    let extra = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw.uniform(1)));
    assert!(extra.is_err(), "the roster draw was the only call");
}

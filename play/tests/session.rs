//! Config, claims, and one socket game.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;
use std::{fs, thread};

use sim::{Claim, PlayerId};

const SAMPLE: &str = r#"{
  "seed": 1,
  "stage_cap": 32,
  "players": 3,
  "urs": "enumerated",
  "roster": "random",
  "characters": [
    { "name": "D", "alignment": "evil", "demon": true, "predicate": true },
    { "name": "X", "alignment": "good", "demon": false, "predicate": true },
    { "name": "Y", "alignment": "good", "demon": false, "predicate": { "demon": "P1" } }
  ],
  "seats": [
    { "play": "human" },
    { "play": { "level": 1 }, "watch": true, "step": true },
    { "play": "cover", "watch": true }
  ]
}"#;

#[test]
fn readme_config_loads_six_rosters_and_the_seat_plans() {
    let loaded = play::load(SAMPLE).expect("sample config");
    assert_eq!(loaded.game.rosters.len(), 6);
    assert_eq!(loaded.game.characters[0].name, "D");
    assert_eq!(loaded.game.characters[1].name, "X");
    assert_eq!(loaded.game.characters[2].name, "Y");
    assert_eq!(loaded.predicate_text[2], "demon is P1");
    let play::Assignment::Seats(seats) = &loaded.assignment else {
        panic!("sample uses a seat list");
    };
    assert_eq!(seats[0].label, "human");
    assert!(seats[0].watch);
    assert!(!seats[0].step);
    assert_eq!(seats[1].label, "Level 1");
    assert_eq!(seats[1].true_level, 1);
    assert!(seats[1].watch && seats[1].step);
    assert_eq!(seats[2].label, "Cover");
    assert!(seats[2].watch && !seats[2].step);
}

#[test]
fn roles_follow_the_dealt_roster() {
    let text = SAMPLE.replace("\"roster\": \"random\"", "\"roster\": 0");
    let text = text.replace(
        "\"seats\": [
    { \"play\": \"human\" },
    { \"play\": { \"level\": 1 }, \"watch\": true, \"step\": true },
    { \"play\": \"cover\", \"watch\": true }
  ]",
        "\"seats_by_role\": {
    \"demon\": { \"play\": \"human\" },
    \"evil\": { \"play\": \"cover\", \"watch\": true },
    \"good\": { \"play\": \"level0\" }
  }",
    );
    let loaded = play::load(&text).expect("role config");
    let seats = play::resolve_seats(&loaded, 0).expect("roster 0");
    assert_eq!(seats[0].label, "human");
    assert_eq!(seats[1].label, "Level 0");
    assert_eq!(seats[2].label, "Level 0");
    assert!(loaded.game.demon_of[0] == sim::PlayerId(0));
}

#[test]
fn the_next_player_is_the_demon_follows_that_character() {
    let text = r#"{
      "seed": 1,
      "stage_cap": 8,
      "players": 3,
      "urs": "enumerated",
      "roster": "random",
      "characters": [
        { "name": "D", "alignment": "evil", "demon": true, "predicate": true },
        { "name": "X", "alignment": "good", "demon": false, "predicate": true },
        { "name": "Y", "alignment": "good", "demon": false, "predicate": { "demon": 1 } }
      ],
      "seats": [
        { "play": "stub" },
        { "play": "stub" },
        { "play": "stub" }
      ]
    }"#;
    let loaded = play::load(text).expect("relative predicate");
    assert_eq!(loaded.predicate_text[2], "the next player is the demon");
    let holds = [true, false, false, true, true, false];
    for (index, expected) in holds.into_iter().enumerate() {
        assert_eq!(
            loaded.game.characters[2]
                .predicate
                .contains(sim::RosterId(index as u32)),
            expected,
            "roster {index}"
        );
    }
}

#[test]
fn level_k_attributes_are_rejected() {
    let text = SAMPLE.replace(
        "\"play\": \"cover\", \"watch\": true",
        "\"play\": \"cover\", \"watch\": true, \"attributes\": \"levelk\"",
    );
    match play::load(&text) {
        Err(err) => assert!(err.contains("level 0"), "{err}"),
        Ok(_) => panic!("level-k attributes should be rejected"),
    }
}

#[test]
fn claims_match_the_prompt_language() {
    let names = vec!["D".into(), "X".into(), "Y".into()];
    let claim = |text| play::parse_claim(text, &names, 3, 6).expect(text);
    assert!(matches!(
        claim("demon P3"),
        play::Parsed::Claim(Claim::SeatIsDemon(player)) if player == PlayerId(2)
    ));
    assert!(matches!(
        claim("demon 0"),
        play::Parsed::Claim(Claim::SeatIsDemon(player)) if player == PlayerId(0)
    ));
    assert!(matches!(
        claim("P2 is D"),
        play::Parsed::Claim(Claim::SeatIs(player, character))
            if player == PlayerId(1) && character.0 == 0
    ));
    assert!(matches!(
        claim("P1 is Evil"),
        play::Parsed::Claim(Claim::SeatAlign(player, sim::Alignment::Evil)) if player == PlayerId(0)
    ));
    assert!(matches!(
        claim("Y"),
        play::Parsed::Claim(Claim::PredicateHolds(character)) if character.0 == 2
    ));
    assert!(matches!(claim("cell"), play::Parsed::Claim(Claim::OwnCell)));
    assert!(matches!(
        claim("not demon P1"),
        play::Parsed::Claim(Claim::Not(_))
    ));
    assert!(matches!(
        claim("demon P1 and P2 is X"),
        play::Parsed::Claim(Claim::And(_))
    ));
    assert!(matches!(
        claim("demon P1 or P2 is D"),
        play::Parsed::Claim(Claim::Or(_))
    ));
    assert!(matches!(
        claim("(demon P1) and not (P2 is D)"),
        play::Parsed::Claim(Claim::And(_))
    ));
    assert!(matches!(
        claim("rosters 0,2,4"),
        play::Parsed::Rosters(ids) if ids == vec![0, 2, 4]
    ));
    assert!(play::parse_claim("nope", &names, 3, 6).is_err());
    assert!(play::parse_claim("demon 9", &names, 3, 6).is_err());
    assert!(play::parse_claim("", &names, 3, 6).is_err());
}

#[test]
fn human_commit_finishes_against_level0() {
    let json = r#"{
      "seed": 1,
      "stage_cap": 32,
      "players": 3,
      "urs": "enumerated",
      "roster": 0,
      "characters": [
        { "name": "D", "alignment": "evil", "demon": true, "predicate": true },
        { "name": "X", "alignment": "good", "demon": false, "predicate": true },
        { "name": "Y", "alignment": "good", "demon": false, "predicate": { "demon": "P1" } }
      ],
      "seats": [
        { "play": "level0" },
        { "play": "level0" },
        { "play": "human" }
      ]
    }"#;
    let dir = std::env::temp_dir().join(format!(
        "play-session-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp session dir");
    let session_dir = dir.clone();
    let handle = thread::spawn(move || play::run_session(json, &session_dir, false));
    let sock_path = dir.join("seat-2.sock");
    for _ in 0..100 {
        if sock_path.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut stream = UnixStream::connect(&sock_path).expect("attach to the human seat");
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .expect("timeout");
    let setup = read_until(&mut stream, "say <claim>");
    assert!(setup.contains("You are seat 2 (P3)."), "{setup}");
    assert!(setup.contains("Y, Good"), "{setup}");
    stream.write_all(b"d\n").expect("commit");
    let _vote = read_until(&mut stream, "Vote seats");
    stream.write_all(b"\n").expect("empty ballot");
    let end = read_until(&mut stream, "Utility:");
    assert!(end.contains("Utility:"), "{end}");
    let result = handle.join().expect("session thread");
    assert!(result.is_ok(), "{result:?}");
    let _ = fs::remove_dir_all(&dir);
}

fn read_until(stream: &mut UnixStream, needle: &str) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 512];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => panic!("eof before {needle}: {}", String::from_utf8_lossy(&buf)),
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                let text = String::from_utf8_lossy(&buf);
                if text.contains(needle) {
                    return text.into_owned();
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::TimedOut
                    || err.kind() == std::io::ErrorKind::WouldBlock =>
            {
                panic!("timeout before {needle}: {}", String::from_utf8_lossy(&buf));
            }
            Err(err) => panic!("{err}: {}", String::from_utf8_lossy(&buf)),
        }
    }
}

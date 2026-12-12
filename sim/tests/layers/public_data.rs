//! Bitsets, the intern pool, masks, predicate compilation, and the enumerator.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use sim::{
    compile_predicate, enumerate_injections, try_from_rows, Alignment, BitSet, Character,
    CharacterId, CharacterSpec, GameError, PlayerId, PlayerMask, PredicateFormula, Roster,
    RosterId, SetPool,
};

use crate::common::{
    four_seat, four_seat_character_specs, four_seat_rows, member_names, roster_names, six,
    six_cells, six_character_specs, six_roster_rows,
};

fn hash_of(set: &BitSet) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    set.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn from_ids_matches_contains_iter_and_roster_count() {
    let set = BitSet::from_ids(3, [RosterId(0), RosterId(2), RosterId(0)]);
    assert_eq!(set.roster_count(), 3);
    assert!(set.contains(RosterId(0)));
    assert!(!set.contains(RosterId(1)));
    assert!(set.contains(RosterId(2)));
    assert!(!set.contains(RosterId(3)));
    assert_eq!(
        set.iter().collect::<Vec<_>>(),
        vec![RosterId(0), RosterId(2)]
    );
}

#[test]
fn from_ids_keeps_high_bits_clear_across_a_word_boundary() {
    let set = BitSet::from_ids(70, [RosterId(0), RosterId(63), RosterId(64), RosterId(69)]);
    assert_eq!(
        set.iter().map(|roster| roster.0).collect::<Vec<_>>(),
        vec![0, 63, 64, 69]
    );
    let again = BitSet::from_ids(70, [RosterId(69), RosterId(0), RosterId(64), RosterId(63)]);
    assert_eq!(set, again);
    assert_eq!(hash_of(&set), hash_of(&again));
    let wider = BitSet::from_ids(71, [RosterId(0), RosterId(63), RosterId(64), RosterId(69)]);
    assert_ne!(set, wider);
}

#[test]
#[should_panic(expected = "outside 0..3")]
fn from_ids_rejects_an_id_past_the_width() {
    let _ = BitSet::from_ids(3, [RosterId(3)]);
}

#[test]
fn equal_bitsets_share_a_set_id_and_later_interns_do_not_move_it() {
    let mut pool = SetPool::new();
    assert!(pool.is_empty());
    let first = BitSet::from_ids(3, [RosterId(0), RosterId(1)]);
    let id = pool.intern(first.clone());
    assert_eq!(id.0, 0);
    assert_eq!(
        pool.intern(BitSet::from_ids(3, [RosterId(1), RosterId(0)])),
        id
    );
    let other = pool.intern(BitSet::from_ids(3, [RosterId(2)]));
    assert_eq!(other.0, 1);
    assert_ne!(id, other);
    let different_width = pool.intern(BitSet::from_ids(4, [RosterId(0), RosterId(1)]));
    assert_eq!(different_width.0, 2);
    assert_eq!(pool.intern(first.clone()), id);
    assert_eq!(pool.get(id), &first);
    assert_eq!(pool.len(), 3);
}

#[test]
#[should_panic(expected = "was not issued")]
fn get_rejects_an_id_this_pool_did_not_issue() {
    let pool = SetPool::new();
    let _ = pool.get(sim::SetId(0));
}

#[test]
fn player_mask_inserts_removes_and_counts() {
    let mut mask = PlayerMask::full(3);
    assert!(mask.contains(PlayerId(0)));
    assert!(mask.contains(PlayerId(2)));
    assert!(!mask.contains(PlayerId(3)));
    assert_eq!(mask.count(), 3);
    mask.remove(PlayerId(3));
    assert_eq!(mask.count(), 3);
    mask.insert(PlayerId(3));
    assert_eq!(mask.count(), 4);
    mask.remove(PlayerId(1));
    assert!(!mask.contains(PlayerId(1)));
    assert_eq!(mask.count(), 3);
    assert_eq!(PlayerMask::full(0).count(), 0);
    assert_eq!(PlayerMask::full(64).count(), 64);
}

#[test]
#[should_panic(expected = "at most 64")]
fn player_mask_rejects_more_than_64_players() {
    let _ = PlayerMask::full(65);
}

#[test]
fn scripted_draw_returns_the_queue_in_order() {
    use sim::Draw;
    let mut draw = sim::ScriptedDraw::new(vec![2, 0, 1]);
    assert_eq!(draw.uniform(6), 2);
    assert_eq!(draw.uniform(3), 0);
    assert_eq!(draw.uniform(4), 1);
}

#[test]
#[should_panic(expected = "scripted draw exhausted")]
fn scripted_draw_panics_when_the_queue_is_empty() {
    use sim::Draw;
    let mut draw = sim::ScriptedDraw::new(Vec::<usize>::new());
    let _ = draw.uniform(3);
}

#[test]
#[should_panic(expected = "outside 0..2")]
fn scripted_draw_panics_when_the_value_is_out_of_range() {
    use sim::Draw;
    let mut draw = sim::ScriptedDraw::new(vec![2]);
    let _ = draw.uniform(2);
}

#[test]
#[should_panic(expected = "upper bound must be positive")]
fn scripted_draw_panics_on_a_zero_upper_bound() {
    use sim::Draw;
    let mut draw = sim::ScriptedDraw::new(vec![0]);
    let _ = draw.uniform(0);
}

#[test]
fn six_fixture_matches_the_note() {
    let game = six();
    let expected = [
        vec!["D", "X", "Y"],
        vec!["D", "Y", "X"],
        vec!["X", "D", "Y"],
        vec!["X", "Y", "D"],
        vec!["Y", "D", "X"],
        vec!["Y", "X", "D"],
    ];
    for (roster, names) in expected.iter().enumerate() {
        assert_eq!(roster_names(&game, roster), *names);
    }
    assert_eq!(
        game.demon_of,
        vec![
            PlayerId(0),
            PlayerId(0),
            PlayerId(1),
            PlayerId(2),
            PlayerId(1),
            PlayerId(2)
        ]
    );
    assert!(game
        .characters
        .iter()
        .all(|character| !character.demon || character.alignment == Alignment::Evil));
    for character in &game.characters {
        if character.name == "Y" {
            assert_eq!(
                character
                    .predicate
                    .iter()
                    .map(|roster| roster.0)
                    .collect::<Vec<_>>(),
                vec![0, 1]
            );
        } else {
            assert_eq!(character.predicate.roster_count(), 6);
            assert_eq!(character.predicate.iter().count(), 6);
        }
    }
    let cells = six_cells();
    assert_eq!(
        member_names(&game, &cells.members[0][1]),
        vec![vec!["X", "D", "Y"], vec!["X", "Y", "D"]]
    );
    assert_eq!(
        member_names(&game, &cells.members[1][3]),
        vec![vec!["X", "Y", "D"]]
    );
    assert_eq!(
        member_names(&game, &cells.members[2][3]),
        vec![vec!["X", "Y", "D"], vec!["Y", "X", "D"]]
    );
    assert_eq!(
        member_names(&game, &cells.members[1][2]),
        vec![vec!["X", "D", "Y"], vec!["Y", "D", "X"]]
    );
    assert_eq!(
        member_names(&game, &cells.members[2][2]),
        vec![vec!["X", "D", "Y"]]
    );
}

#[test]
fn four_seat_fixture_splits_demon_from_evil_and_keeps_a_and_b() {
    let game = four_seat();
    assert_eq!(roster_names(&game, 0), vec!["D", "E", "G", "H"]);
    assert_eq!(roster_names(&game, 6), vec!["G", "E", "D", "H"]);
    assert_eq!(game.demon_of[0], PlayerId(0));
    assert_eq!(game.demon_of[6], PlayerId(2));
    for roster in 0..6 {
        assert_eq!(game.char_of[roster][0], CharacterId(0));
        assert_eq!(game.demon_of[roster], PlayerId(0));
        assert_eq!(game.good_count[roster], 2);
        assert_eq!(game.evil_count[roster], 2);
    }
    let e = &game.characters[1];
    assert!(!e.demon);
    assert_eq!(e.alignment, Alignment::Evil);
    assert!(e.predicate.contains(RosterId(0)));
    assert!(e.predicate.contains(RosterId(6)));
    assert!(!e.predicate.contains(RosterId(1)));
}

fn bare_characters(game_characters: &[Character]) -> Vec<Character> {
    game_characters.to_vec()
}

#[test]
fn compile_predicate_separates_demon_hood_from_alignment() {
    let four = four_seat();
    let characters = bare_characters(&four.characters);
    let rosters = four_seat_rows();
    let demon = compile_predicate(
        &PredicateFormula::SeatIsDemon(PlayerId(1)),
        &characters,
        &rosters,
    )
    .expect("seat 1 is the demon");
    let evil = compile_predicate(
        &PredicateFormula::SeatAlign(PlayerId(1), Alignment::Evil),
        &characters,
        &rosters,
    )
    .expect("seat 1 is evil");
    assert_eq!(demon.iter().count(), 0);
    assert_eq!(
        evil.iter().map(|roster| roster.0).collect::<Vec<_>>(),
        vec![0, 1, 6]
    );
    assert_ne!(demon, evil);

    let six_game = six();
    let y = compile_predicate(
        &PredicateFormula::SeatIsDemon(PlayerId(0)),
        &six_game.characters,
        &six_roster_rows(),
    )
    .expect("Y");
    assert_eq!(
        y.iter().map(|roster| roster.0).collect::<Vec<_>>(),
        vec![0, 1]
    );
    let evil_seat0 = compile_predicate(
        &PredicateFormula::SeatAlign(PlayerId(0), Alignment::Evil),
        &six_game.characters,
        &six_roster_rows(),
    )
    .expect("seat 0 evil");
    assert_eq!(y, evil_seat0);

    let both = compile_predicate(
        &PredicateFormula::And(vec![
            PredicateFormula::SeatIsDemon(PlayerId(0)),
            PredicateFormula::Not(Box::new(PredicateFormula::False)),
        ]),
        &six_game.characters,
        &six_roster_rows(),
    )
    .expect("and");
    assert_eq!(both, y);
    let empty_or = compile_predicate(
        &PredicateFormula::Or(vec![]),
        &six_game.characters,
        &six_roster_rows(),
    )
    .expect("empty or");
    assert_eq!(empty_or.iter().count(), 0);
    let empty_and = compile_predicate(
        &PredicateFormula::And(vec![]),
        &six_game.characters,
        &six_roster_rows(),
    )
    .expect("empty and");
    assert_eq!(empty_and.iter().count(), 6);
}

#[test]
fn try_from_rows_rejects_illegal_games() {
    let specs = six_character_specs();
    let short = vec![Roster(vec![CharacterId(0), CharacterId(1)])];
    let err = try_from_rows(specs.clone(), short).expect_err("n < 3");
    assert_eq!(err, GameError::TooFewPlayers { n: 2 });

    let mut dup = specs.clone();
    dup[1].name = "D".to_string();
    let err = try_from_rows(dup, six_roster_rows()).expect_err("duplicate name");
    assert!(matches!(err, GameError::DuplicateName { .. }));

    let mut good_demon = specs.clone();
    good_demon[0].alignment = Alignment::Good;
    let err = try_from_rows(good_demon, six_roster_rows()).expect_err("good demon");
    assert!(matches!(
        err,
        GameError::DemonNotEvil {
            character: CharacterId(0)
        }
    ));

    let repeated = vec![Roster(vec![CharacterId(1), CharacterId(1), CharacterId(0)])];
    let err = try_from_rows(specs, repeated).expect_err("duplicate character");
    assert!(matches!(err, GameError::DuplicateCharacter { .. }));

    let two_evil = vec![
        CharacterSpec {
            name: "D".to_string(),
            alignment: Alignment::Evil,
            demon: true,
            predicate: PredicateFormula::True,
        },
        CharacterSpec {
            name: "E".to_string(),
            alignment: Alignment::Evil,
            demon: false,
            predicate: PredicateFormula::True,
        },
        CharacterSpec {
            name: "X".to_string(),
            alignment: Alignment::Good,
            demon: false,
            predicate: PredicateFormula::True,
        },
    ];
    let minority = vec![Roster(vec![CharacterId(0), CharacterId(1), CharacterId(2)])];
    let err = try_from_rows(two_evil, minority).expect_err("good minority");
    assert!(matches!(err, GameError::GoodMinority { .. }));
}

#[test]
fn try_from_rows_rebuilds_the_literal_games() {
    let loaded = try_from_rows(six_character_specs(), six_roster_rows()).expect("six");
    let literal = six();
    assert_eq!(loaded.rosters, literal.rosters);
    assert_eq!(loaded.char_of, literal.char_of);
    assert_eq!(loaded.align_of, literal.align_of);
    assert_eq!(loaded.demon_of, literal.demon_of);
    assert_eq!(loaded.good_count, literal.good_count);
    assert_eq!(loaded.evil_count, literal.evil_count);
    assert_eq!(
        loaded.characters[2]
            .predicate
            .iter()
            .map(|r| r.0)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );

    let four = try_from_rows(four_seat_character_specs(), four_seat_rows()).expect("four seat");
    assert_eq!(four.demon_of, four_seat().demon_of);
    assert_eq!(four.char_of, four_seat().char_of);
    assert_eq!(
        four.characters[1]
            .predicate
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>(),
        vec![0, 6]
    );
}

#[test]
fn enumerate_injections_regenerates_six_and_keeps_cells_at_x_y_d() {
    let loaded = enumerate_injections(3, six_character_specs()).expect("injections");
    let mut names: Vec<Vec<String>> = (0..loaded.rosters.len())
        .map(|roster| roster_names(&loaded, roster))
        .collect();
    names.sort();
    let mut expected: Vec<Vec<String>> = six_roster_rows()
        .iter()
        .map(|roster| {
            roster
                .0
                .iter()
                .map(|id| ["D", "X", "Y"][id.0 as usize].to_string())
                .collect()
        })
        .collect();
    expected.sort();
    assert_eq!(names, expected);

    let target = names_index(&loaded, &["X", "Y", "D"]);
    let cells = sim::partition(&loaded);
    assert_eq!(
        member_names(&loaded, cell_members(&cells, 0, target)),
        sorted_names(&[vec!["X", "D", "Y"], vec!["X", "Y", "D"]])
    );
    assert_eq!(
        member_names(&loaded, cell_members(&cells, 1, target)),
        sorted_names(&[vec!["X", "Y", "D"]])
    );
    assert_eq!(
        member_names(&loaded, cell_members(&cells, 2, target)),
        sorted_names(&[vec!["X", "Y", "D"], vec!["Y", "X", "D"]])
    );
    let obs = sim::observation_at(&loaded, PlayerId(1), RosterId(target as u32));
    assert_eq!(loaded.characters[obs.character.0 as usize].name, "Y");
    assert!(!obs.predicate_holds);
    assert_eq!(obs.demon_player, None);
}

fn names_index(game: &sim::StaticGame, names: &[&str]) -> usize {
    (0..game.rosters.len())
        .find(|roster| roster_names(game, *roster) == names)
        .expect("roster")
}

fn cell_members(cells: &sim::CellPartition, player: usize, roster: usize) -> &BitSet {
    let cell = cells.cell_id[player][roster];
    &cells.members[player][cell.0 as usize]
}

fn sorted_names(rows: &[Vec<&str>]) -> Vec<Vec<String>> {
    let mut names: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().map(|name| (*name).to_string()).collect())
        .collect();
    names.sort();
    names
}

#[test]
fn bitset_algebra_is_intersection_union_complement_and_count() {
    let left = BitSet::from_ids(6, [RosterId(0), RosterId(1), RosterId(2)]);
    let right = BitSet::from_ids(6, [RosterId(2), RosterId(3)]);
    assert_eq!(
        left.and(&right).iter().map(|r| r.0).collect::<Vec<_>>(),
        vec![2]
    );
    assert_eq!(
        left.or(&right).iter().map(|r| r.0).collect::<Vec<_>>(),
        vec![0, 1, 2, 3]
    );
    assert_eq!(
        left.complement().iter().map(|r| r.0).collect::<Vec<_>>(),
        vec![3, 4, 5]
    );
    assert!(BitSet::from_ids(6, [RosterId(2)]).is_subset(&left));
    assert!(!right.is_subset(&left));
    assert!(left.intersects(&right));
    assert!(!left.intersects(&BitSet::from_ids(6, [RosterId(5)])));
    assert_eq!(left.count(), 3);
    assert_eq!(left.complement().roster_count(), 6);
    let _ = HashSet::<BitSet>::new();
}

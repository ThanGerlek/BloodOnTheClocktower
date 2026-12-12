//! Observations, the information partition, and `K`.

use std::collections::BTreeMap;

use sim::{
    holds_at, knows, knows_extension, observation_at, partition, setup_agent, CellId,
    CellPartition, Epistemic, Observation, PlayerId, RosterId, SetupError,
};

use crate::common::{four_seat, id_set, pid, rid, six, six_cells};

#[test]
fn observations_and_cells_at_roster_3_match_the_note() {
    let game = six();
    let cells = partition(&game);
    expect_obs(
        &cells,
        0,
        3,
        Observation {
            character: sim::CharacterId(1),
            predicate_holds: true,
            demon_player: None,
        },
        &[2, 3],
    );
    expect_obs(
        &cells,
        1,
        3,
        Observation {
            character: sim::CharacterId(2),
            predicate_holds: false,
            demon_player: None,
        },
        &[3],
    );
    expect_obs(
        &cells,
        2,
        3,
        Observation {
            character: sim::CharacterId(0),
            predicate_holds: true,
            demon_player: Some(PlayerId(2)),
        },
        &[3, 5],
    );
    let at_two = &cells;
    assert_eq!(member_ids(at_two, 1, 2), vec![2, 4]);
    assert_eq!(member_ids(at_two, 2, 2), vec![2]);

    let direct = observation_at(&game, PlayerId(1), RosterId(3));
    assert_eq!(direct.predicate_holds, false);
    assert_eq!(direct.demon_player, None);
    let good = observation_at(&game, PlayerId(0), RosterId(3));
    assert_eq!(good.demon_player, None);
}

#[test]
fn nested_knowledge_on_the_original_cells() {
    let cells = six_cells();
    let table = sim::CellTable::from_weights(&crate::common::uniform_weights(&cells));
    let not_m = id_set(6, &[0, 1, 3, 4, 5]);
    let m = id_set(6, &[2]);
    assert!(!knows(&cells, pid(0), rid(3), &m));
    assert!(knows(&cells, pid(1), rid(3), &not_m));
    assert!(knows(&cells, pid(2), rid(3), &not_m));
    assert!(!knows(&cells, pid(0), rid(3), &not_m));

    let nested = Epistemic::Knows(
        pid(0),
        Box::new(Epistemic::Knows(
            pid(2),
            Box::new(Epistemic::Prop(not_m.clone())),
        )),
    );
    assert!(!holds_at(&nested, &cells, &table, rid(3)));
    assert!(knows(&cells, pid(2), rid(3), &not_m));

    let exact = id_set(6, &[3]);
    assert!(knows(&cells, pid(1), rid(3), &exact));
    let p1_knows_roster = Epistemic::Knows(
        pid(0),
        Box::new(Epistemic::Knows(pid(1), Box::new(Epistemic::Prop(exact)))),
    );
    assert!(!holds_at(&p1_knows_roster, &cells, &table, rid(3)));

    let p0_cell = id_set(6, &[2, 3]);
    let p2_cell = id_set(6, &[3, 5]);
    assert!(knows(&cells, pid(1), rid(3), &p0_cell));
    assert!(knows(&cells, pid(1), rid(3), &p2_cell));

    let extension = knows_extension(&cells, pid(2), &not_m);
    assert!(extension.contains(rid(3)));
    assert!(!extension.contains(rid(2)));
}

#[test]
fn partition_matches_the_hand_cells_by_observation() {
    let game = six();
    let actual = groups(&partition(&game));
    let expected = groups(&six_cells());
    assert_eq!(actual, expected);
}

#[test]
fn four_seat_pointer_splits_the_minion_and_the_demon_cell_holds_every_d_on_p1() {
    let game = four_seat();
    let a = observation_at(&game, PlayerId(1), RosterId(0));
    let b = observation_at(&game, PlayerId(1), RosterId(6));
    assert_eq!(a.character, b.character);
    assert!(a.predicate_holds);
    assert_eq!(a.predicate_holds, b.predicate_holds);
    assert_eq!(a.demon_player, Some(PlayerId(0)));
    assert_eq!(b.demon_player, Some(PlayerId(2)));
    let good = observation_at(&game, PlayerId(2), RosterId(0));
    assert_eq!(good.demon_player, None);

    let cells = partition(&game);
    assert_eq!(member_ids(&cells, 0, 0), vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(member_ids(&cells, 1, 0), vec![0]);
}

#[test]
fn setup_agent_matches_the_observation_and_does_not_take_a_roster() {
    let game = six();
    let cells = six_cells();
    let obs = cells.cell_obs[0][1];
    let agent = setup_agent(&game, &cells, PlayerId(0), obs, 2, 1).expect("cell");
    assert_eq!(agent.me, PlayerId(0));
    assert_eq!(agent.obs, obs);
    assert_eq!(agent.cell, CellId(1));
    assert_eq!(agent.true_level, 2);
    assert_eq!(agent.attributes, 1);

    let missing = Observation {
        character: sim::CharacterId(0),
        predicate_holds: false,
        demon_player: Some(PlayerId(0)),
    };
    let err = setup_agent(&game, &cells, PlayerId(0), missing, 0, 0).expect_err("missing");
    assert_eq!(
        err,
        SetupError::NoMatchingCell {
            player: PlayerId(0)
        }
    );

    let mut ambiguous = cells.clone();
    ambiguous.cell_obs[0].push(obs);
    ambiguous.members[0].push(id_set(6, &[0]));
    let err = setup_agent(&game, &ambiguous, PlayerId(0), obs, 0, 0).expect_err("ambiguous");
    assert_eq!(
        err,
        SetupError::AmbiguousCell {
            player: PlayerId(0)
        }
    );
}

fn member_ids(cells: &CellPartition, player: usize, roster: usize) -> Vec<u32> {
    let cell = cells.cell_id[player][roster];
    cells.members[player][cell.0 as usize]
        .iter()
        .map(|roster| roster.0)
        .collect()
}

fn expect_obs(
    cells: &CellPartition,
    player: usize,
    roster: usize,
    observation: Observation,
    members: &[u32],
) {
    let cell = cells.cell_id[player][roster];
    assert_eq!(cells.cell_obs[player][cell.0 as usize], observation);
    assert_eq!(member_ids(cells, player, roster), members);
}

fn groups(cells: &CellPartition) -> Vec<BTreeMap<(u16, u8, u8), Vec<u32>>> {
    cells
        .cell_obs
        .iter()
        .enumerate()
        .map(|(player, observations)| {
            let mut grouped = BTreeMap::new();
            for (cell, observation) in observations.iter().enumerate() {
                let key = (
                    observation.character.0,
                    u8::from(observation.predicate_holds),
                    observation
                        .demon_player
                        .map(|player| player.0 as u8)
                        .unwrap_or(u8::MAX),
                );
                let members: Vec<u32> = cells.members[player][cell]
                    .iter()
                    .map(|roster| roster.0)
                    .collect();
                grouped.insert(key, members);
            }
            grouped
        })
        .collect()
}

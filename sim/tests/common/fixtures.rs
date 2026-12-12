//! Literal games. Loaders are not called here; tests that exercise them call them.

use sim::{
    Alignment, BitSet, CellId, CellPartition, Character, CharacterId, CharacterSpec, Observation,
    PlayerId, PredicateFormula, Roster, RosterId, StaticGame,
};

pub fn pid(n: u16) -> PlayerId {
    PlayerId(n)
}

pub fn rid(n: u32) -> RosterId {
    RosterId(n)
}

pub fn cid(n: u32) -> CellId {
    CellId(n)
}

pub fn ch(n: u16) -> CharacterId {
    CharacterId(n)
}

fn bits(width: usize, ids: &[u32]) -> BitSet {
    BitSet::from_ids(width, ids.iter().copied().map(RosterId))
}

fn character(name: &str, alignment: Alignment, demon: bool, predicate: BitSet) -> Character {
    Character {
        name: name.to_string(),
        alignment,
        demon,
        predicate,
    }
}

fn fill_columns(characters: &[Character], rosters: &[Roster]) -> StaticGame {
    let mut char_of = Vec::new();
    let mut align_of = Vec::new();
    let mut demon_of = Vec::new();
    let mut good_count = Vec::new();
    let mut evil_count = Vec::new();
    for roster in rosters {
        let mut seats = Vec::new();
        let mut alignments = Vec::new();
        let mut demon = None;
        let mut good = 0u16;
        let mut evil = 0u16;
        for (seat, character_id) in roster.0.iter().copied().enumerate() {
            let character = &characters[character_id.0 as usize];
            seats.push(character_id);
            alignments.push(character.alignment);
            match character.alignment {
                Alignment::Good => good += 1,
                Alignment::Evil => evil += 1,
            }
            if character.demon {
                demon = Some(PlayerId(seat as u16));
            }
        }
        char_of.push(seats);
        align_of.push(alignments);
        demon_of.push(demon.expect("literal roster has a demon"));
        good_count.push(good);
        evil_count.push(evil);
    }
    StaticGame {
        characters: characters.to_vec(),
        rosters: rosters.to_vec(),
        char_of,
        align_of,
        demon_of,
        good_count,
        evil_count,
    }
}

/// Six-roster example. `PlayerId(0)` is P1. `Y`'s predicate is "seat 0 is the demon".
pub fn six() -> StaticGame {
    let width = 6;
    let everyone = bits(width, &[0, 1, 2, 3, 4, 5]);
    let seat0_demon = bits(width, &[0, 1]);
    let characters = vec![
        character("D", Alignment::Evil, true, everyone.clone()),
        character("X", Alignment::Good, false, everyone),
        character("Y", Alignment::Good, false, seat0_demon),
    ];
    let rosters = six_roster_rows();
    fill_columns(&characters, &rosters)
}

pub fn six_roster_rows() -> Vec<Roster> {
    vec![
        Roster(vec![ch(0), ch(1), ch(2)]),
        Roster(vec![ch(0), ch(2), ch(1)]),
        Roster(vec![ch(1), ch(0), ch(2)]),
        Roster(vec![ch(1), ch(2), ch(0)]),
        Roster(vec![ch(2), ch(0), ch(1)]),
        Roster(vec![ch(2), ch(1), ch(0)]),
    ]
}

pub fn six_character_specs() -> Vec<CharacterSpec> {
    vec![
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
        CharacterSpec {
            name: "Y".to_string(),
            alignment: Alignment::Good,
            demon: false,
            predicate: PredicateFormula::SeatIsDemon(pid(0)),
        },
    ]
}

fn obs(character: u16, predicate_holds: bool, demon: Option<u16>) -> Observation {
    Observation {
        character: ch(character),
        predicate_holds,
        demon_player: demon.map(pid),
    }
}

/// Hand partition of [`six`], cell ids assigned by ascending minimum roster.
///
/// Numeric ids are this fixture's labeling. [`sim::partition`] may label differently.
pub fn six_cells() -> CellPartition {
    let width = 6;
    CellPartition {
        cell_id: vec![
            vec![cid(0), cid(0), cid(1), cid(1), cid(2), cid(2)],
            vec![cid(0), cid(1), cid(2), cid(3), cid(2), cid(0)],
            vec![cid(0), cid(1), cid(2), cid(3), cid(1), cid(3)],
        ],
        members: vec![
            vec![
                bits(width, &[0, 1]),
                bits(width, &[2, 3]),
                bits(width, &[4, 5]),
            ],
            vec![
                bits(width, &[0, 5]),
                bits(width, &[1]),
                bits(width, &[2, 4]),
                bits(width, &[3]),
            ],
            vec![
                bits(width, &[0]),
                bits(width, &[1, 4]),
                bits(width, &[2]),
                bits(width, &[3, 5]),
            ],
        ],
        cell_obs: vec![
            vec![
                obs(0, true, Some(0)),
                obs(1, true, None),
                obs(2, false, None),
            ],
            vec![
                obs(1, true, None),
                obs(2, true, None),
                obs(0, true, Some(1)),
                obs(2, false, None),
            ],
            vec![
                obs(2, true, None),
                obs(1, true, None),
                obs(2, false, None),
                obs(0, true, Some(2)),
            ],
        ],
    }
}

/// `D` on P1 in every placement of `E, G, H`, plus row B `G, E, D, H`.
///
/// `E`'s predicate holds on A (row 0) and B (row 6) only, so the minion's cell at A is `{0}`.
pub fn four_seat() -> StaticGame {
    let width = 7;
    let everyone = bits(width, &[0, 1, 2, 3, 4, 5, 6]);
    let e_predicate = bits(width, &[0, 6]);
    let characters = vec![
        character("D", Alignment::Evil, true, everyone.clone()),
        character("E", Alignment::Evil, false, e_predicate),
        character("G", Alignment::Good, false, everyone.clone()),
        character("H", Alignment::Good, false, everyone),
    ];
    fill_columns(&characters, &four_seat_rows())
}

pub fn four_seat_rows() -> Vec<Roster> {
    vec![
        Roster(vec![ch(0), ch(1), ch(2), ch(3)]),
        Roster(vec![ch(0), ch(1), ch(3), ch(2)]),
        Roster(vec![ch(0), ch(2), ch(1), ch(3)]),
        Roster(vec![ch(0), ch(2), ch(3), ch(1)]),
        Roster(vec![ch(0), ch(3), ch(1), ch(2)]),
        Roster(vec![ch(0), ch(3), ch(2), ch(1)]),
        Roster(vec![ch(2), ch(1), ch(0), ch(3)]),
    ]
}

pub fn four_seat_character_specs() -> Vec<CharacterSpec> {
    let e_holds = PredicateFormula::Or(vec![seat_row(&[0, 1, 2, 3]), seat_row(&[2, 1, 0, 3])]);
    vec![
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
            predicate: e_holds,
        },
        CharacterSpec {
            name: "G".to_string(),
            alignment: Alignment::Good,
            demon: false,
            predicate: PredicateFormula::True,
        },
        CharacterSpec {
            name: "H".to_string(),
            alignment: Alignment::Good,
            demon: false,
            predicate: PredicateFormula::True,
        },
    ]
}

fn seat_row(characters: &[u16]) -> PredicateFormula {
    PredicateFormula::And(
        characters
            .iter()
            .enumerate()
            .map(|(seat, character)| PredicateFormula::SeatIs(pid(seat as u16), ch(*character)))
            .collect(),
    )
}

pub fn roster_names(game: &StaticGame, roster: usize) -> Vec<String> {
    game.rosters[roster]
        .0
        .iter()
        .map(|id| game.characters[id.0 as usize].name.clone())
        .collect()
}

pub fn member_names(game: &StaticGame, members: &BitSet) -> Vec<Vec<String>> {
    let mut names: Vec<Vec<String>> = members
        .iter()
        .map(|roster| roster_names(game, roster.0 as usize))
        .collect();
    names.sort();
    names
}

/// Weights `1/|cell|` on each cell's members. The row sums to the cell count.
pub fn uniform_weights(cells: &CellPartition) -> Vec<Vec<f64>> {
    let players = cells.cell_id.len();
    let rosters = cells.cell_id.first().map(Vec::len).unwrap_or(0);
    let mut weights = vec![vec![0.0; rosters]; players];
    for (player, cells_of) in cells.members.iter().enumerate() {
        for members in cells_of {
            let ids: Vec<_> = members.iter().collect();
            let share = 1.0 / ids.len() as f64;
            for roster in ids {
                weights[player][roster.0 as usize] = share;
            }
        }
    }
    weights
}

pub fn full_set(width: usize) -> BitSet {
    bits(width, &(0..width as u32).collect::<Vec<_>>())
}

pub fn id_set(width: usize, ids: &[u32]) -> BitSet {
    bits(width, ids)
}

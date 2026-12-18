//! Public rules: characters, predicate formulas, the roster table, and its columns.
//!
//! [`StaticGame`] is immutable for the life of a play. The [`crate::SetPool`] is not
//! part of it. [`PlayerId`]`(0)` is the note's P1.

use crate::bitset::BitSet;
use crate::ids::{CharacterId, PlayerId, RosterId};

/// Team a character scores for.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
pub enum Alignment {
    /// Utility is the game score.
    Good,
    /// Utility is one minus the game score.
    Evil,
}

/// A named character. `predicate` is compiled once, at load, to a subset of the URS.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct Character {
    /// Unique within the game.
    pub name: String,
    /// Good or Evil. A demon is Evil.
    pub alignment: Alignment,
    /// Whether this character is in the public demon set.
    pub demon: bool,
    /// Rosters in which this character's predicate holds.
    pub predicate: BitSet,
}

/// One assignment of characters to seats. Index `i` is [`PlayerId`]`(i)`.
#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct Roster(pub Vec<CharacterId>);

/// Load-time formula compiled to a [`BitSet`] by scanning the roster table once.
///
/// The language is seats, alignments, and demon-hood. It is not the play-time
/// [`crate::Claim`] language: there is no knowledge operator here.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum PredicateFormula {
    /// Seat `player` holds `character`.
    SeatIs(PlayerId, CharacterId),
    /// Seat `player` has this alignment.
    SeatAlign(PlayerId, Alignment),
    /// Seat `player` is the demon. This is not the same formula as "seat is Evil".
    SeatIsDemon(PlayerId),
    /// The seat `offset` steps clockwise from `owner` is the demon.
    ///
    /// `0` is `owner`'s own seat. Negative offsets step the other way. The table
    /// wraps. Rosters that do not seat `owner` are false.
    RelativeDemon {
        /// Character this predicate belongs to.
        owner: CharacterId,
        /// Steps clockwise from that character's seat.
        offset: i32,
    },
    /// The seat `offset` steps clockwise from `owner` has this alignment.
    RelativeAlign {
        /// Character this predicate belongs to.
        owner: CharacterId,
        /// Steps clockwise from that character's seat.
        offset: i32,
        /// Team that seat must have.
        alignment: Alignment,
    },
    /// The seat `offset` steps clockwise from `owner` holds `character`.
    RelativeIs {
        /// Character this predicate belongs to.
        owner: CharacterId,
        /// Steps clockwise from that character's seat.
        offset: i32,
        /// Character that must sit there.
        character: CharacterId,
    },
    /// `character` is seated somewhere in the roster.
    InPlay(CharacterId),
    /// A count, or the demon's seat index, is even or odd.
    ///
    /// The demon's seat index uses the table's numbering: the first seat is `0`,
    /// which is even.
    Parity {
        /// What is being counted.
        of: ParityOf,
        /// `true` for even, `false` for odd.
        even: bool,
    },
    /// Conjunction. Empty is true.
    And(Vec<PredicateFormula>),
    /// Disjunction. Empty is false.
    Or(Vec<PredicateFormula>),
    /// Negation relative to the roster table.
    Not(Box<PredicateFormula>),
    /// The whole roster table.
    True,
    /// No rosters.
    False,
}

/// What [`PredicateFormula::Parity`] looks at.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum ParityOf {
    /// How many Evil seats the roster has.
    Evil,
    /// How many Good seats the roster has.
    Good,
    /// The demon's seat index. The first seat is `0`.
    DemonSeat,
}

/// Character as supplied to the loaders, before its predicate is compiled.
#[derive(Clone, Debug)]
pub struct CharacterSpec {
    /// Unique within the game.
    pub name: String,
    /// Good or Evil. A demon is Evil.
    pub alignment: Alignment,
    /// Whether this character is in the public demon set.
    pub demon: bool,
    /// Formula compiled against the roster table this loader keeps.
    pub predicate: PredicateFormula,
}

/// Why [`try_from_rows`] or [`enumerate_injections`] rejected a description.
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum GameError {
    /// `N < 3`.
    TooFewPlayers {
        /// Player count that was rejected.
        n: usize,
    },
    /// [`crate::PlayerMask`] cannot represent `n` players.
    TooManyPlayers {
        /// Player count that was rejected.
        n: usize,
    },
    /// Two characters share `name`.
    DuplicateName {
        /// The repeated name.
        name: String,
    },
    /// `character` is marked demon and is not Evil.
    DemonNotEvil {
        /// Character that was marked demon.
        character: CharacterId,
    },
    /// Roster `roster` assigns `character` twice.
    DuplicateCharacter {
        /// Index of the roster in the input.
        roster: usize,
        /// Character assigned more than once.
        character: CharacterId,
    },
    /// Roster `roster` does not contain exactly one demon. `count` is how many it has.
    DemonCount {
        /// Index of the roster in the input.
        roster: usize,
        /// How many demons that roster has.
        count: usize,
    },
    /// Roster `roster` has fewer Good seats than Evil seats.
    GoodMinority {
        /// Index of the roster in the input.
        roster: usize,
    },
    /// Roster `roster` has length `len`; the table's width is `expected`.
    UnevenRoster {
        /// Index of the roster in the input.
        roster: usize,
        /// Length of that roster.
        len: usize,
        /// Length of the first roster.
        expected: usize,
    },
    /// A formula names a seat outside the table.
    BadSeat {
        /// Seat the formula named.
        player: PlayerId,
    },
    /// A formula or roster names a character outside the character list.
    BadCharacter {
        /// Character id that was out of range.
        character: CharacterId,
    },
    /// The loader kept no rosters.
    EmptyUrs,
    /// `characters < players`, so no injection exists.
    PoolSmallerThanTable {
        /// Size of the character pool.
        characters: usize,
        /// Number of seats.
        players: usize,
    },
}

/// Immutable public game.
///
/// Hand-built values are for fixtures. [`try_from_rows`] is what establishes the
/// invariants below; a literal can break them, and the other functions may assume
/// they hold.
///
/// - `rosters`, `char_of`, `align_of`, `demon_of`, `good_count`, and `evil_count`
///   all have length `R`.
/// - Every roster has the same length `N`, with `3 <= N <= 64`.
/// - Character ids in a roster are unique and in range. Exactly one seat is a
///   demon, `demon_of[k]` is that seat, and `good_count[k] >= evil_count[k]`.
///   The two counts sum to `N`.
/// - `characters[c].demon` implies `characters[c].alignment == Evil`. Names are unique.
/// - `characters[c].predicate` has width `R`.
/// - `char_of[k][i]` is the character on that seat, and `align_of[k][i]` is that
///   character's alignment.
#[derive(Clone, Eq, PartialEq, Debug)]
pub struct StaticGame {
    /// Character list. Index `c` is [`CharacterId`]`(c)`.
    pub characters: Vec<Character>,
    /// Roster table. Index `k` is [`crate::RosterId`]`(k as u32)`.
    pub rosters: Vec<Roster>,
    /// `char_of[k][i]` is the character on seat `i` in roster `k`.
    pub char_of: Vec<Vec<CharacterId>>,
    /// `align_of[k][i]` is that character's alignment.
    pub align_of: Vec<Vec<Alignment>>,
    /// `demon_of[k]` is the unique demon seat in roster `k`.
    pub demon_of: Vec<PlayerId>,
    /// Good seats in roster `k`.
    pub good_count: Vec<u16>,
    /// Evil seats in roster `k`.
    pub evil_count: Vec<u16>,
}

/// Build a game from an explicit roster list.
///
/// `N` is the common roster length. Reject `N < 3`, `N > 64`, duplicate names, a
/// Good demon, a repeated character, a roster whose demon count is not 1, and a
/// roster with fewer Good seats than Evil seats. Compile each predicate against
/// the rows that were kept, then fill `char_of`, `align_of`, `demon_of`,
/// `good_count`, and `evil_count`.
///
/// Character ids are indices into `characters`, in the order given. Roster ids
/// are indices into `rosters`, in the order given.
pub fn try_from_rows(
    characters: Vec<CharacterSpec>,
    rosters: Vec<Roster>,
) -> Result<StaticGame, GameError> {
    if rosters.is_empty() {
        return Err(GameError::EmptyUrs);
    }
    let n = rosters[0].0.len();
    if n < 3 {
        return Err(GameError::TooFewPlayers { n });
    }
    if n > 64 {
        return Err(GameError::TooManyPlayers { n });
    }
    reject_duplicate_names(&characters)?;
    reject_good_demons(&characters)?;
    for (roster_index, roster) in rosters.iter().enumerate() {
        reject_roster(&characters, roster_index, roster, n)?;
    }

    let width = rosters.len();
    let mut compiled: Vec<Character> = characters
        .iter()
        .map(|spec| Character {
            name: spec.name.clone(),
            alignment: spec.alignment,
            demon: spec.demon,
            predicate: BitSet::from_ids(width, std::iter::empty()),
        })
        .collect();
    for (index, spec) in characters.iter().enumerate() {
        compiled[index].predicate = compile_predicate(&spec.predicate, &compiled, &rosters)?;
    }
    Ok(with_columns(compiled, rosters))
}

/// Compile `formula` against `rosters`.
///
/// Demon-hood reads [`Character::demon`]. Alignment reads the character on that
/// seat. The result has width `rosters.len()`, with high bits clear. `And` of no
/// clauses is every roster. `Or` of no clauses is none.
///
/// Returns [`GameError::BadSeat`] or [`GameError::BadCharacter`] when the formula
/// names an index the slices do not have. Panics if the character predicates are
/// consulted for anything other than alignment and demon-hood; this function does
/// not read [`Character::predicate`].
pub fn compile_predicate(
    formula: &PredicateFormula,
    characters: &[Character],
    rosters: &[Roster],
) -> Result<BitSet, GameError> {
    let n = rosters
        .iter()
        .map(|roster| roster.0.len())
        .min()
        .unwrap_or(0);
    check_formula(formula, characters.len(), n)?;
    let mut members = Vec::new();
    for (index, roster) in rosters.iter().enumerate() {
        if holds(formula, characters, &roster.0)? {
            members.push(RosterId(index as u32));
        }
    }
    Ok(BitSet::from_ids(rosters.len(), members))
}

/// Injections of `characters` into `n` labeled seats, then the demon and majority filters.
///
/// The pool has size `C = characters.len()`. The unfiltered assignments are the
/// injections of `C` characters into `N` seats (`C! / (C - N)!` when `C >= N`),
/// not the permutations of a fixed list of length `N`. Keep a row only when it
/// has exactly one demon and at least as many Good seats as Evil seats. Compile
/// predicates on the rows that remain, so a predicate is a subset of the filtered
/// table.
///
/// Reject `n < 3`, `n > 64`, duplicate names, a Good demon, `C < n`, and a filter
/// that keeps nothing. Row order must be deterministic and must not depend on hash
/// iteration. Callers must not treat that order as part of the game.
pub fn enumerate_injections(
    n: usize,
    characters: Vec<CharacterSpec>,
) -> Result<StaticGame, GameError> {
    if n < 3 {
        return Err(GameError::TooFewPlayers { n });
    }
    if n > 64 {
        return Err(GameError::TooManyPlayers { n });
    }
    reject_duplicate_names(&characters)?;
    reject_good_demons(&characters)?;
    if characters.len() < n {
        return Err(GameError::PoolSmallerThanTable {
            characters: characters.len(),
            players: n,
        });
    }
    let rosters = injections(&characters, n);
    if rosters.is_empty() {
        return Err(GameError::EmptyUrs);
    }
    try_from_rows(characters, rosters)
}

fn reject_duplicate_names(characters: &[CharacterSpec]) -> Result<(), GameError> {
    let mut seen = std::collections::BTreeSet::new();
    for spec in characters {
        if !seen.insert(spec.name.as_str()) {
            return Err(GameError::DuplicateName {
                name: spec.name.clone(),
            });
        }
    }
    Ok(())
}

fn reject_good_demons(characters: &[CharacterSpec]) -> Result<(), GameError> {
    for (index, spec) in characters.iter().enumerate() {
        if spec.demon && spec.alignment != Alignment::Evil {
            return Err(GameError::DemonNotEvil {
                character: CharacterId(index as u16),
            });
        }
    }
    Ok(())
}

fn reject_roster(
    characters: &[CharacterSpec],
    roster_index: usize,
    roster: &Roster,
    n: usize,
) -> Result<(), GameError> {
    if roster.0.len() != n {
        return Err(GameError::UnevenRoster {
            roster: roster_index,
            len: roster.0.len(),
            expected: n,
        });
    }
    let mut seen = vec![false; characters.len()];
    let mut demons = 0usize;
    let mut good = 0u16;
    let mut evil = 0u16;
    for id in &roster.0 {
        let index = id.0 as usize;
        if index >= characters.len() {
            return Err(GameError::BadCharacter { character: *id });
        }
        if seen[index] {
            return Err(GameError::DuplicateCharacter {
                roster: roster_index,
                character: *id,
            });
        }
        seen[index] = true;
        let spec = &characters[index];
        if spec.demon {
            demons += 1;
        }
        match spec.alignment {
            Alignment::Good => good += 1,
            Alignment::Evil => evil += 1,
        }
    }
    if demons != 1 {
        return Err(GameError::DemonCount {
            roster: roster_index,
            count: demons,
        });
    }
    if good < evil {
        return Err(GameError::GoodMinority {
            roster: roster_index,
        });
    }
    Ok(())
}

fn check_formula(
    formula: &PredicateFormula,
    character_count: usize,
    n: usize,
) -> Result<(), GameError> {
    match formula {
        PredicateFormula::SeatIs(player, character) => {
            check_seat(*player, n)?;
            if character.0 as usize >= character_count {
                return Err(GameError::BadCharacter {
                    character: *character,
                });
            }
            Ok(())
        }
        PredicateFormula::SeatAlign(player, _) | PredicateFormula::SeatIsDemon(player) => {
            check_seat(*player, n)
        }
        PredicateFormula::RelativeDemon { owner, .. }
        | PredicateFormula::RelativeAlign { owner, .. } => check_character(*owner, character_count),
        PredicateFormula::RelativeIs {
            owner, character, ..
        } => {
            check_character(*owner, character_count)?;
            check_character(*character, character_count)
        }
        PredicateFormula::InPlay(character) => check_character(*character, character_count),
        PredicateFormula::Parity { .. } => Ok(()),
        PredicateFormula::And(clauses) | PredicateFormula::Or(clauses) => {
            for clause in clauses {
                check_formula(clause, character_count, n)?;
            }
            Ok(())
        }
        PredicateFormula::Not(inner) => check_formula(inner, character_count, n),
        PredicateFormula::True | PredicateFormula::False => Ok(()),
    }
}

fn check_character(character: CharacterId, character_count: usize) -> Result<(), GameError> {
    if character.0 as usize >= character_count {
        Err(GameError::BadCharacter { character })
    } else {
        Ok(())
    }
}

fn check_seat(player: PlayerId, n: usize) -> Result<(), GameError> {
    if player.0 as usize >= n {
        Err(GameError::BadSeat { player })
    } else {
        Ok(())
    }
}

fn holds(
    formula: &PredicateFormula,
    characters: &[Character],
    roster: &[CharacterId],
) -> Result<bool, GameError> {
    match formula {
        PredicateFormula::SeatIs(player, character) => Ok(roster[player.0 as usize] == *character),
        PredicateFormula::SeatAlign(player, alignment) => {
            let character = seated(characters, roster, *player)?;
            Ok(character.alignment == *alignment)
        }
        PredicateFormula::SeatIsDemon(player) => {
            let character = seated(characters, roster, *player)?;
            Ok(character.demon)
        }
        PredicateFormula::RelativeDemon { owner, offset } => {
            Ok(relative_seat(roster, *owner, *offset)
                .is_some_and(|seat| characters[roster[seat].0 as usize].demon))
        }
        PredicateFormula::RelativeAlign {
            owner,
            offset,
            alignment,
        } => Ok(relative_seat(roster, *owner, *offset)
            .is_some_and(|seat| characters[roster[seat].0 as usize].alignment == *alignment)),
        PredicateFormula::RelativeIs {
            owner,
            offset,
            character,
        } => {
            Ok(relative_seat(roster, *owner, *offset)
                .is_some_and(|seat| roster[seat] == *character))
        }
        PredicateFormula::InPlay(character) => Ok(roster.contains(character)),
        PredicateFormula::Parity { of, even } => Ok(parity_holds(characters, roster, *of) == *even),
        PredicateFormula::And(clauses) => {
            let mut value = true;
            for clause in clauses {
                value &= holds(clause, characters, roster)?;
            }
            Ok(value)
        }
        PredicateFormula::Or(clauses) => {
            let mut value = false;
            for clause in clauses {
                value |= holds(clause, characters, roster)?;
            }
            Ok(value)
        }
        PredicateFormula::Not(inner) => Ok(!holds(inner, characters, roster)?),
        PredicateFormula::True => Ok(true),
        PredicateFormula::False => Ok(false),
    }
}

/// Seat `offset` steps clockwise from `owner`, wrapping. `None` when `owner` is not seated.
fn relative_seat(roster: &[CharacterId], owner: CharacterId, offset: i32) -> Option<usize> {
    let seat = roster.iter().position(|id| *id == owner)?;
    let n = roster.len() as i32;
    if n == 0 {
        return None;
    }
    Some((seat as i32 + offset).rem_euclid(n) as usize)
}

/// `true` when the count or the demon's seat index is even.
fn parity_holds(characters: &[Character], roster: &[CharacterId], of: ParityOf) -> bool {
    match of {
        ParityOf::Evil => {
            roster
                .iter()
                .filter(|id| characters[id.0 as usize].alignment == Alignment::Evil)
                .count()
                % 2
                == 0
        }
        ParityOf::Good => {
            roster
                .iter()
                .filter(|id| characters[id.0 as usize].alignment == Alignment::Good)
                .count()
                % 2
                == 0
        }
        ParityOf::DemonSeat => roster
            .iter()
            .position(|id| characters[id.0 as usize].demon)
            .is_some_and(|seat| seat % 2 == 0),
    }
}

fn seated<'a>(
    characters: &'a [Character],
    roster: &[CharacterId],
    player: PlayerId,
) -> Result<&'a Character, GameError> {
    let id = roster[player.0 as usize];
    characters
        .get(id.0 as usize)
        .ok_or(GameError::BadCharacter { character: id })
}

fn with_columns(characters: Vec<Character>, rosters: Vec<Roster>) -> StaticGame {
    let mut char_of = Vec::with_capacity(rosters.len());
    let mut align_of = Vec::with_capacity(rosters.len());
    let mut demon_of = Vec::with_capacity(rosters.len());
    let mut good_count = Vec::with_capacity(rosters.len());
    let mut evil_count = Vec::with_capacity(rosters.len());
    for roster in &rosters {
        let mut seats = Vec::with_capacity(roster.0.len());
        let mut alignments = Vec::with_capacity(roster.0.len());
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
        demon_of.push(demon.expect("validated roster has one demon"));
        good_count.push(good);
        evil_count.push(evil);
    }
    StaticGame {
        characters,
        rosters,
        char_of,
        align_of,
        demon_of,
        good_count,
        evil_count,
    }
}

fn injections(characters: &[CharacterSpec], n: usize) -> Vec<Roster> {
    let mut rows = Vec::new();
    let mut used = vec![false; characters.len()];
    let mut current = Vec::with_capacity(n);
    visit(characters, n, &mut used, &mut current, &mut rows);
    rows
}

fn visit(
    characters: &[CharacterSpec],
    n: usize,
    used: &mut [bool],
    current: &mut Vec<CharacterId>,
    rows: &mut Vec<Roster>,
) {
    if current.len() == n {
        if one_demon_and_good_majority(characters, current) {
            rows.push(Roster(current.clone()));
        }
        return;
    }
    for index in 0..characters.len() {
        if used[index] {
            continue;
        }
        used[index] = true;
        current.push(CharacterId(index as u16));
        visit(characters, n, used, current, rows);
        current.pop();
        used[index] = false;
    }
}

fn one_demon_and_good_majority(characters: &[CharacterSpec], seats: &[CharacterId]) -> bool {
    let mut demons = 0usize;
    let mut good = 0usize;
    let mut evil = 0usize;
    for id in seats {
        let spec = &characters[id.0 as usize];
        if spec.demon {
            demons += 1;
        }
        match spec.alignment {
            Alignment::Good => good += 1,
            Alignment::Evil => evil += 1,
        }
    }
    demons == 1 && good >= evil
}

//! Public rules: characters, predicate formulas, the roster table, and its columns.
//!
//! [`StaticGame`] is immutable for the life of a play. The [`crate::SetPool`] is not
//! part of it. [`PlayerId`]`(0)` is the note's P1.

use crate::bitset::BitSet;
use crate::ids::{CharacterId, PlayerId};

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
#[allow(unused_variables)]
pub fn try_from_rows(
    characters: Vec<CharacterSpec>,
    rosters: Vec<Roster>,
) -> Result<StaticGame, GameError> {
    todo!("game::try_from_rows")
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
#[allow(unused_variables)]
pub fn compile_predicate(
    formula: &PredicateFormula,
    characters: &[Character],
    rosters: &[Roster],
) -> Result<BitSet, GameError> {
    todo!("game::compile_predicate")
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
#[allow(unused_variables)]
pub fn enumerate_injections(
    n: usize,
    characters: Vec<CharacterSpec>,
) -> Result<StaticGame, GameError> {
    todo!("game::enumerate_injections")
}

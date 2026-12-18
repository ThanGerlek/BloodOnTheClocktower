//! Talk claims: the words a seat types, and the words a set is printed as.

use sim::{Alignment, BitSet, Claim, PlayerId, QueryCtx, RosterId};

use crate::config::{pname, seat_token};

/// A parsed `say` body.
#[derive(Clone, Debug)]
pub enum Parsed {
    /// A claim the engine can compile.
    Claim(Claim),
    /// Exactly these roster ids.
    Rosters(Vec<u32>),
}

/// Parse the text after `say`.
///
/// `characters` are the public names. `players` and `rosters` bound the indexes.
pub fn parse_claim(
    text: &str,
    characters: &[String],
    players: usize,
    rosters: usize,
) -> Result<Parsed, String> {
    let tokens = tokenize(text);
    let mut parser = Parser {
        tokens: &tokens,
        index: 0,
        characters,
        players,
        rosters,
    };
    if parser.eat_word("rosters") {
        let ids = parser.roster_ids()?;
        parser.end()?;
        return Ok(Parsed::Rosters(ids));
    }
    let claim = parser.parse_or()?;
    parser.end()?;
    Ok(Parsed::Claim(claim))
}

/// A short name for `set`, plus the roster ids.
///
/// Atoms and their negations use the claim words. Anything else is the roster list.
/// `speaker` is that seat's query, so `cell` can match their own cell.
pub fn explain(set: &BitSet, speaker: &QueryCtx) -> String {
    let atoms = atoms(speaker);
    for (label, bits) in &atoms {
        if bits == set {
            return format!("{label} ({})", roster_list(set));
        }
    }
    for (label, bits) in &atoms {
        if &bits.complement() == set {
            return format!("not ({label}) ({})", roster_list(set));
        }
    }
    roster_list(set)
}

#[allow(clippy::needless_range_loop)] // the index is the seat, used across every roster
fn atoms(speaker: &QueryCtx) -> Vec<(String, BitSet)> {
    let game = speaker.game;
    let width = game.rosters.len();
    let players = game.rosters[0].0.len();
    let mut atoms = Vec::new();
    for seat in 0..players {
        let player = PlayerId(seat as u16);
        atoms.push((
            format!("demon {}", pname(player)),
            where_roster(width, |roster| game.demon_of[roster] == player),
        ));
    }
    for seat in 0..players {
        let player = PlayerId(seat as u16);
        for (index, character) in game.characters.iter().enumerate() {
            let id = sim::CharacterId(index as u16);
            atoms.push((
                format!("{} is {}", pname(player), character.name),
                where_roster(width, |roster| game.char_of[roster][seat] == id),
            ));
        }
    }
    for seat in 0..players {
        let player = PlayerId(seat as u16);
        for alignment in [Alignment::Good, Alignment::Evil] {
            let name = match alignment {
                Alignment::Good => "Good",
                Alignment::Evil => "Evil",
            };
            atoms.push((
                format!("{} is {name}", pname(player)),
                where_roster(width, |roster| game.align_of[roster][seat] == alignment),
            ));
        }
    }
    for character in &game.characters {
        atoms.push((character.name.clone(), character.predicate.clone()));
    }
    let me = speaker.me.0 as usize;
    let cell = speaker.cell.0 as usize;
    if let Some(members) = speaker
        .cells
        .members
        .get(me)
        .and_then(|cells| cells.get(cell))
    {
        atoms.push(("cell".to_string(), members.clone()));
    }
    atoms
}

fn where_roster(width: usize, mut pred: impl FnMut(usize) -> bool) -> BitSet {
    BitSet::from_ids(
        width,
        (0..width)
            .filter(|roster| pred(*roster))
            .map(|roster| RosterId(roster as u32)),
    )
}

/// `rosters 0, 2, 5 (3/6)`, or `rosters (0/6)` when the set is empty.
pub fn roster_list(set: &BitSet) -> String {
    let ids: Vec<String> = set.iter().map(|roster| roster.0.to_string()).collect();
    if ids.is_empty() {
        format!("rosters (0/{})", set.roster_count())
    } else {
        format!(
            "rosters {} ({}/{})",
            ids.join(", "),
            set.count(),
            set.roster_count()
        )
    }
}

struct Parser<'a> {
    tokens: &'a [Tok],
    index: usize,
    characters: &'a [String],
    players: usize,
    rosters: usize,
}

impl Parser<'_> {
    fn parse_or(&mut self) -> Result<Claim, String> {
        let mut left = self.parse_and()?;
        while self.eat_word("or") {
            let right = self.parse_and()?;
            left = Claim::Or(vec![left, right]);
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Claim, String> {
        let mut left = self.parse_not()?;
        while self.eat_word("and") {
            let right = self.parse_not()?;
            left = Claim::And(vec![left, right]);
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Claim, String> {
        if self.eat_word("not") {
            let inner = self.parse_not()?;
            return Ok(Claim::Not(Box::new(inner)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Claim, String> {
        if self.eat_symbol("(") {
            let inner = self.parse_or()?;
            if !self.eat_symbol(")") {
                return Err("missing )".to_string());
            }
            return Ok(inner);
        }
        if self.eat_word("cell") {
            return Ok(Claim::OwnCell);
        }
        if self.eat_word("demon") {
            let seat = self.seat()?;
            return Ok(Claim::SeatIsDemon(seat));
        }
        let Some(word) = self.bump_word() else {
            return Err("enter s, d, or say <claim>".to_string());
        };
        if self.eat_word("is") {
            let seat = seat_token(&word, self.players)?;
            let value = self
                .bump_word()
                .ok_or_else(|| "say needs a character or Good or Evil after is".to_string())?;
            return match value.to_ascii_lowercase().as_str() {
                "good" => Ok(Claim::SeatAlign(seat, Alignment::Good)),
                "evil" => Ok(Claim::SeatAlign(seat, Alignment::Evil)),
                _ => {
                    let id = self.character_id(&value)?;
                    Ok(Claim::SeatIs(seat, id))
                }
            };
        }
        let id = self.character_id(&word)?;
        Ok(Claim::PredicateHolds(id))
    }

    fn roster_ids(&mut self) -> Result<Vec<u32>, String> {
        let mut ids = Vec::new();
        while let Some(word) = self.peek_word() {
            if word.parse::<u32>().is_err() {
                break;
            }
            let word = self.bump_word().expect("peeked");
            let id: u32 = word.parse().expect("digits");
            if id as usize >= self.rosters {
                return Err(format!("roster {id} is outside 0..{}", self.rosters));
            }
            ids.push(id);
            let _ = self.eat_symbol(",");
        }
        if ids.is_empty() {
            return Err("rosters needs at least one roster id".to_string());
        }
        Ok(ids)
    }

    fn seat(&mut self) -> Result<PlayerId, String> {
        let word = self
            .bump_word()
            .ok_or_else(|| "say needs a seat".to_string())?;
        seat_token(&word, self.players)
    }

    fn character_id(&self, name: &str) -> Result<sim::CharacterId, String> {
        self.characters
            .iter()
            .position(|character| character == name)
            .map(|index| sim::CharacterId(index as u16))
            .ok_or_else(|| format!("unknown character {name}"))
    }

    fn end(&self) -> Result<(), String> {
        if self.index == self.tokens.len() {
            Ok(())
        } else {
            Err("enter s, d, or say <claim>".to_string())
        }
    }

    fn eat_word(&mut self, word: &str) -> bool {
        match self.tokens.get(self.index) {
            Some(Tok::Word(found)) if found == word => {
                self.index += 1;
                true
            }
            _ => false,
        }
    }

    fn eat_symbol(&mut self, symbol: &str) -> bool {
        let matched = match self.tokens.get(self.index) {
            Some(Tok::LParen) if symbol == "(" => true,
            Some(Tok::RParen) if symbol == ")" => true,
            Some(Tok::Comma) if symbol == "," => true,
            _ => false,
        };
        if matched {
            self.index += 1;
        }
        matched
    }

    fn peek_word(&self) -> Option<&str> {
        match self.tokens.get(self.index) {
            Some(Tok::Word(word)) => Some(word),
            _ => None,
        }
    }

    fn bump_word(&mut self) -> Option<String> {
        match self.tokens.get(self.index) {
            Some(Tok::Word(word)) => {
                self.index += 1;
                Some(word.clone())
            }
            _ => None,
        }
    }
}

enum Tok {
    Word(String),
    LParen,
    RParen,
    Comma,
}

fn tokenize(text: &str) -> Vec<Tok> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, tokens: &mut Vec<Tok>| {
        if !word.is_empty() {
            tokens.push(Tok::Word(std::mem::take(word)));
        }
    };
    for ch in text.chars() {
        match ch {
            '(' => {
                flush(&mut word, &mut tokens);
                tokens.push(Tok::LParen);
            }
            ')' => {
                flush(&mut word, &mut tokens);
                tokens.push(Tok::RParen);
            }
            ',' => {
                flush(&mut word, &mut tokens);
                tokens.push(Tok::Comma);
            }
            ch if ch.is_whitespace() => flush(&mut word, &mut tokens),
            _ => word.push(ch),
        }
    }
    flush(&mut word, &mut tokens);
    tokens
}

/// Seat label used in prompts. `0` is `seat 0 (P1)`.
pub fn seat_label(player: PlayerId) -> String {
    format!("seat {} ({})", player.0, pname(player))
}

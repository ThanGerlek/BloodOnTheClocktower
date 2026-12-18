//! JSON config: characters, rosters, and who plays each seat.

use serde::Deserialize;
use sim::{
    enumerate_injections, try_from_rows, Alignment, CharacterId, CharacterSpec, Level0, PlayerId,
    PredicateFormula, Roster, StaticGame,
};

/// A loaded game and the controllers, before the roster is drawn.
pub struct Loaded {
    /// Public rules.
    pub game: StaticGame,
    /// Predicate text, one entry per character, for the setup line.
    pub predicate_text: Vec<String>,
    /// Seed for the speaker draw, and for a random roster.
    pub seed: u64,
    /// Deliberation stages before the play stops without a vote.
    pub stage_cap: u32,
    /// `random`, or one roster id.
    pub roster: RosterPick,
    /// Fixed seats, or a role that is resolved after the roster is known.
    pub assignment: Assignment,
}

/// How the dealt roster is chosen.
#[derive(Clone, Copy)]
pub enum RosterPick {
    /// Uniform over the roster table.
    Random,
    /// This roster id, every time.
    Fixed(usize),
}

/// Controllers in seat order, or by demon / other Evil / Good.
pub enum Assignment {
    /// One plan per seat.
    Seats(Vec<SeatPlan>),
    /// Applied after the roster draw.
    Roles {
        /// The demon seat.
        demon: SeatPlan,
        /// Evil seats other than the demon.
        evil: SeatPlan,
        /// Good seats.
        good: SeatPlan,
    },
}

/// Who plays one seat, and whether a terminal is required.
#[derive(Clone)]
pub struct SeatPlan {
    /// Real actions.
    pub controller: Controller,
    /// Policy that fills this seat's table. Level 0 only.
    pub attributed: Level0,
    /// Open a socket for this seat.
    pub watch: bool,
    /// Wait for enter before a bot's action counts.
    pub step: bool,
    /// Stored on the agent. The level-k depth, or 0.
    pub true_level: u32,
    /// Short name printed on the attach line.
    pub label: String,
}

/// A human, or one of the pure policies.
#[derive(Clone, Copy)]
pub enum Controller {
    /// The attached terminal.
    Human,
    /// Level 0.
    Level0(Level0),
    /// Level-k search. The depth is at least 1.
    LevelK(u32, Level0),
    /// Focal.
    Focal,
    /// Cover.
    Cover,
    /// Reply.
    Reply,
    /// Demon support.
    DemonSupport,
    /// Respond, attributing singleton votes.
    Respond,
    /// Silence, an empty ballot, and a fixed murder.
    Stub,
    /// Diagnosis.
    Diagnose,
    /// Mirror.
    Mirror,
    /// Margin.
    Margin,
    /// Bayes.
    Bayes,
}

/// Parse `text` into a game and seat plans.
pub fn load(text: &str) -> Result<Loaded, String> {
    let file: File = serde_json::from_str(text).map_err(|err| format!("config: {err}"))?;
    if file.urs != "enumerated" && file.urs != "rows" {
        return Err(format!(
            "urs must be \"enumerated\" or \"rows\", not {}",
            file.urs
        ));
    }
    let players = player_count(&file)?;
    let mut predicate_text = Vec::new();
    let mut specs = Vec::new();
    for (index, character) in file.characters.iter().enumerate() {
        let alignment = parse_alignment(&character.alignment)?;
        let (formula, text) = formula(
            &character.predicate,
            players,
            &file.characters,
            CharacterId(index as u16),
        )?;
        predicate_text.push(text);
        specs.push(CharacterSpec {
            name: character.name.clone(),
            alignment,
            demon: character.demon,
            predicate: formula,
        });
    }
    let game = match file.urs.as_str() {
        "enumerated" => {
            enumerate_injections(players, specs).map_err(|err| format!("game: {err:?}"))?
        }
        "rows" => {
            let rows = file.rows.as_ref().ok_or("urs \"rows\" needs a rows list")?;
            let rosters = rows
                .iter()
                .map(|row| roster_row(row, &file.characters))
                .collect::<Result<Vec<_>, _>>()?;
            try_from_rows(specs, rosters).map_err(|err| format!("game: {err:?}"))?
        }
        other => {
            return Err(format!(
                "urs must be \"enumerated\" or \"rows\", not {other}"
            ))
        }
    };
    if game.rosters[0].0.len() != players {
        return Err(format!(
            "players is {players}, but the roster width is {}",
            game.rosters[0].0.len()
        ));
    }
    let roster = match file.roster {
        RosterFile::Name(ref name) if name == "random" => RosterPick::Random,
        RosterFile::Name(ref name) => {
            return Err(format!(
                "roster must be \"random\" or a roster id, not {name}"
            ))
        }
        RosterFile::Fixed(index) => {
            if index >= game.rosters.len() {
                return Err(format!(
                    "roster {index} is outside 0..{}",
                    game.rosters.len()
                ));
            }
            RosterPick::Fixed(index)
        }
    };
    let assignment = match (file.seats, file.seats_by_role) {
        (Some(seats), None) => {
            if seats.len() != players {
                return Err(format!(
                    "seats has {} entries, the game has {players}",
                    seats.len()
                ));
            }
            Assignment::Seats(seats.iter().map(seat_plan).collect::<Result<Vec<_>, _>>()?)
        }
        (None, Some(roles)) => Assignment::Roles {
            demon: seat_plan(&roles.demon)?,
            evil: seat_plan(&roles.evil)?,
            good: seat_plan(&roles.good)?,
        },
        _ => return Err("config needs seats or seats_by_role, and not both".to_string()),
    };
    Ok(Loaded {
        game,
        predicate_text,
        seed: file.seed,
        stage_cap: file.stage_cap,
        roster,
        assignment,
    })
}

/// Seat plans in player order, once `roster` is known.
pub fn resolve_seats(loaded: &Loaded, roster: usize) -> Result<Vec<SeatPlan>, String> {
    match &loaded.assignment {
        Assignment::Seats(seats) => Ok(seats.clone()),
        Assignment::Roles { demon, evil, good } => {
            let demon_seat = loaded.game.demon_of[roster];
            let mut plans = Vec::new();
            for (seat, alignment) in loaded.game.align_of[roster].iter().enumerate() {
                let plan = if PlayerId(seat as u16) == demon_seat {
                    demon
                } else if *alignment == Alignment::Evil {
                    evil
                } else {
                    good
                };
                plans.push(plan.clone());
            }
            Ok(plans)
        }
    }
}

fn player_count(file: &File) -> Result<usize, String> {
    match file.urs.as_str() {
        "enumerated" => file
            .players
            .ok_or_else(|| "enumerated games need players".to_string()),
        "rows" => {
            let rows = file.rows.as_ref().ok_or("urs \"rows\" needs a rows list")?;
            let width = rows.first().map(Vec::len).ok_or("rows is empty")?;
            if let Some(players) = file.players {
                if players != width {
                    return Err(format!("players is {players}, but each row has {width}"));
                }
            }
            if rows.iter().any(|row| row.len() != width) {
                return Err("every roster row must have the same length".to_string());
            }
            Ok(width)
        }
        _ => Ok(file.players.unwrap_or(0)),
    }
}

fn roster_row(row: &[String], characters: &[CharacterFile]) -> Result<Roster, String> {
    let mut ids = Vec::new();
    for name in row {
        let index = characters
            .iter()
            .position(|character| character.name == *name)
            .ok_or_else(|| format!("roster names unknown character {name}"))?;
        ids.push(CharacterId(index as u16));
    }
    Ok(Roster(ids))
}

fn seat_plan(file: &SeatFile) -> Result<SeatPlan, String> {
    let (controller, true_level, label) = controller(&file.play)?;
    let attributed = match file.attributes.as_deref() {
        None | Some("level0-broadcast") => Level0::BroadcastCell,
        Some("level0-silent") => Level0::Silent,
        Some("level0-deceive") => Level0::Deceive,
        Some(other) => {
            return Err(format!(
            "attributes must stay level 0 (\"level0-broadcast\", \"level0-silent\", or \"level0-deceive\"), not {other}"
        ))
        }
    };
    // A level-k seat searches against the same level-0 policy that fills its table.
    let controller = match controller {
        Controller::LevelK(level, _) => Controller::LevelK(level, attributed),
        other => other,
    };
    let human = matches!(controller, Controller::Human);
    let step = file.step && !human;
    let watch = file.watch || step || human;
    Ok(SeatPlan {
        controller,
        attributed,
        watch,
        step,
        true_level,
        label,
    })
}

fn controller(play: &PlayFile) -> Result<(Controller, u32, String), String> {
    match play {
        PlayFile::Name(name) => match name.as_str() {
            "human" => Ok((Controller::Human, 0, "human".to_string())),
            "level0" => Ok((
                Controller::Level0(Level0::BroadcastCell),
                0,
                "Level 0".to_string(),
            )),
            "focal" => Ok((Controller::Focal, 0, "Focal".to_string())),
            "cover" => Ok((Controller::Cover, 0, "Cover".to_string())),
            "reply" => Ok((Controller::Reply, 0, "Reply".to_string())),
            "demon-support" => Ok((Controller::DemonSupport, 0, "Demon support".to_string())),
            "respond" => Ok((Controller::Respond, 0, "Respond".to_string())),
            "stub" => Ok((Controller::Stub, 0, "Stub".to_string())),
            "diagnose" => Ok((Controller::Diagnose, 0, "Diagnose".to_string())),
            "mirror" => Ok((Controller::Mirror, 0, "Mirror".to_string())),
            "margin" => Ok((Controller::Margin, 0, "Margin".to_string())),
            "bayes" => Ok((Controller::Bayes, 0, "Bayes".to_string())),
            other => Err(format!("unknown play {other}")),
        },
        PlayFile::Level0 { level0 } => match level0.as_str() {
            "silent" => Ok((Controller::Level0(Level0::Silent), 0, "Level 0".to_string())),
            "broadcast" => Ok((
                Controller::Level0(Level0::BroadcastCell),
                0,
                "Level 0".to_string(),
            )),
            "deceive" => Ok((
                Controller::Level0(Level0::Deceive),
                0,
                "Level 0 (deceive)".to_string(),
            )),
            other => Err(format!(
                "level0 must be \"silent\", \"broadcast\", or \"deceive\", not {other}"
            )),
        },
        PlayFile::Level { level } => {
            if *level == 0 {
                return Err("level 0 is \"level0\", not {{\"level\": 0}}".to_string());
            }
            Ok((Controller::LevelK(*level, Level0::BroadcastCell), *level, format!("Level {level}")))
        }
    }
}

fn parse_alignment(text: &str) -> Result<Alignment, String> {
    match text.to_ascii_lowercase().as_str() {
        "good" => Ok(Alignment::Good),
        "evil" => Ok(Alignment::Evil),
        other => Err(format!("alignment must be good or evil, not {other}")),
    }
}

fn formula(
    pred: &PredFile,
    players: usize,
    characters: &[CharacterFile],
    owner: CharacterId,
) -> Result<(PredicateFormula, String), String> {
    match pred {
        PredFile::Flag(true) => Ok((PredicateFormula::True, "true".to_string())),
        PredFile::Flag(false) => Ok((PredicateFormula::False, "false".to_string())),
        PredFile::DemonOffset { demon } => {
            let offset =
                i32::try_from(*demon).map_err(|_| format!("offset {demon} is too large"))?;
            Ok((
                PredicateFormula::RelativeDemon { owner, offset },
                offset_fact(offset, "the demon"),
            ))
        }
        PredFile::Demon { demon } => {
            let seat = seat_token(demon, players)?;
            Ok((
                PredicateFormula::SeatIsDemon(seat),
                format!("demon is {}", pname(seat)),
            ))
        }
        PredFile::AlignOffset { align } => {
            let offset =
                i32::try_from(align.0).map_err(|_| format!("offset {} is too large", align.0))?;
            let alignment = parse_alignment(&align.1)?;
            Ok((
                PredicateFormula::RelativeAlign {
                    owner,
                    offset,
                    alignment,
                },
                offset_fact(offset, team_name(alignment)),
            ))
        }
        PredFile::Align { align } => {
            let (seat, alignment) = pair(align, "align")?;
            let seat = seat_token(seat, players)?;
            let alignment = parse_alignment(alignment)?;
            Ok((
                PredicateFormula::SeatAlign(seat, alignment),
                format!("{} is {}", pname(seat), team_name(alignment)),
            ))
        }
        PredFile::SeatOffset { seat } => {
            let offset =
                i32::try_from(seat.0).map_err(|_| format!("offset {} is too large", seat.0))?;
            let id = character_id(&seat.1, characters)?;
            Ok((
                PredicateFormula::RelativeIs {
                    owner,
                    offset,
                    character: id,
                },
                offset_fact(offset, &seat.1),
            ))
        }
        PredFile::Seat { seat } => {
            let (player, character) = pair(seat, "seat")?;
            let player = seat_token(player, players)?;
            let id = character_id(character, characters)?;
            Ok((
                PredicateFormula::SeatIs(player, id),
                format!("{} is {character}", pname(player)),
            ))
        }
        PredFile::InPlay { in_play } => {
            let id = character_id(in_play, characters)?;
            Ok((
                PredicateFormula::InPlay(id),
                format!("{in_play} is in play"),
            ))
        }
        PredFile::Even { even } => parity(even, true, owner),
        PredFile::Odd { odd } => parity(odd, false, owner),
        PredFile::Not { not } => {
            let (inner, text) = formula(not, players, characters, owner)?;
            Ok((
                PredicateFormula::Not(Box::new(inner)),
                format!("not ({text})"),
            ))
        }
        PredFile::And { and } => connect(and, players, characters, owner, true),
        PredFile::Or { or } => connect(or, players, characters, owner, false),
    }
}

fn parity(
    which: &str,
    even: bool,
    _owner: CharacterId,
) -> Result<(PredicateFormula, String), String> {
    let of = parity_of(which)?;
    let side = if even { "even" } else { "odd" };
    let what = match of {
        sim::ParityOf::Evil => "the number of Evil players",
        sim::ParityOf::Good => "the number of Good players",
        sim::ParityOf::DemonSeat => "the demon's seat number",
    };
    Ok((
        PredicateFormula::Parity { of, even },
        format!("{what} is {side}"),
    ))
}

fn parity_of(text: &str) -> Result<sim::ParityOf, String> {
    match text.to_ascii_lowercase().as_str() {
        "evil" => Ok(sim::ParityOf::Evil),
        "good" => Ok(sim::ParityOf::Good),
        "demon" => Ok(sim::ParityOf::DemonSeat),
        other => Err(format!("parity must be evil, good, or demon, not {other}")),
    }
}

/// `0` is you, `1` is the next player, `-1` is the previous player.
pub fn offset_who(offset: i32) -> String {
    match offset {
        0 => "you".to_string(),
        1 => "the next player".to_string(),
        -1 => "the previous player".to_string(),
        n if n > 1 => format!("the player {n} seats after you"),
        n => format!("the player {} seats before you", n.unsigned_abs()),
    }
}

/// "you are the demon" or "the next player is the demon".
pub fn offset_fact(offset: i32, rest: &str) -> String {
    if offset == 0 {
        format!("you are {rest}")
    } else {
        format!("{} is {rest}", offset_who(offset))
    }
}

fn team_name(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Good => "Good",
        Alignment::Evil => "Evil",
    }
}

fn connect(
    parts: &[PredFile],
    players: usize,
    characters: &[CharacterFile],
    owner: CharacterId,
    and: bool,
) -> Result<(PredicateFormula, String), String> {
    let mut formulas = Vec::new();
    let mut texts = Vec::new();
    for part in parts {
        let (formula, text) = formula(part, players, characters, owner)?;
        formulas.push(formula);
        texts.push(text);
    }
    let text = if texts.is_empty() {
        if and { "true" } else { "false" }.to_string()
    } else {
        texts.join(if and { " and " } else { " or " })
    };
    let formula = if and {
        PredicateFormula::And(formulas)
    } else {
        PredicateFormula::Or(formulas)
    };
    Ok((formula, text))
}

fn pair<'a>(values: &'a [String], field: &str) -> Result<(&'a str, &'a str), String> {
    if values.len() != 2 {
        return Err(format!("{field} needs a seat and a value"));
    }
    Ok((values[0].as_str(), values[1].as_str()))
}

fn character_id(name: &str, characters: &[CharacterFile]) -> Result<CharacterId, String> {
    characters
        .iter()
        .position(|character| character.name == name)
        .map(|index| CharacterId(index as u16))
        .ok_or_else(|| format!("unknown character {name}"))
}

/// `P1` is seat 0. A bare number is the seat index.
pub fn seat_token(token: &str, players: usize) -> Result<PlayerId, String> {
    let seat = if let Some(rest) = token.strip_prefix('P').or_else(|| token.strip_prefix('p')) {
        let n: u16 = rest.parse().map_err(|_| format!("unknown seat {token}"))?;
        if n == 0 {
            return Err(format!("unknown seat {token}"));
        }
        u32::from(n - 1)
    } else {
        token
            .parse::<u32>()
            .map_err(|_| format!("unknown seat {token}"))?
    };
    if seat as usize >= players || seat >= 64 {
        return Err(format!("seat {token} is outside 0..{players}"));
    }
    Ok(PlayerId(seat as u16))
}

pub fn pname(player: PlayerId) -> String {
    format!("P{}", u32::from(player.0) + 1)
}

#[derive(Deserialize)]
struct File {
    seed: u64,
    stage_cap: u32,
    players: Option<usize>,
    urs: String,
    roster: RosterFile,
    characters: Vec<CharacterFile>,
    seats: Option<Vec<SeatFile>>,
    seats_by_role: Option<RolesFile>,
    rows: Option<Vec<Vec<String>>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RosterFile {
    Name(String),
    Fixed(usize),
}

#[derive(Deserialize)]
struct CharacterFile {
    name: String,
    alignment: String,
    demon: bool,
    predicate: PredFile,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PredFile {
    Flag(bool),
    DemonOffset { demon: i64 },
    Demon { demon: String },
    AlignOffset { align: (i64, String) },
    Align { align: Vec<String> },
    SeatOffset { seat: (i64, String) },
    Seat { seat: Vec<String> },
    InPlay { in_play: String },
    Even { even: String },
    Odd { odd: String },
    Not { not: Box<PredFile> },
    And { and: Vec<PredFile> },
    Or { or: Vec<PredFile> },
}

#[derive(Deserialize)]
struct SeatFile {
    play: PlayFile,
    #[serde(default)]
    watch: bool,
    #[serde(default)]
    step: bool,
    attributes: Option<String>,
}

#[derive(Deserialize)]
struct RolesFile {
    demon: SeatFile,
    evil: SeatFile,
    good: SeatFile,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PlayFile {
    Name(String),
    Level0 { level0: String },
    Level { level: u32 },
}

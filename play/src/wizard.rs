//! Questions that write a game config.
//!
//! At any prompt, `?` explains the question. On a numbered menu, `? 2` explains
//! item 2. Enter accepts the default in brackets. `quit` writes nothing.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Map, Value};
use sim::{
    enumerate_injections, try_from_rows, Alignment, CharacterId, CharacterSpec, PlayerId,
    PredicateFormula, Roster, StaticGame,
};

use crate::claim::seat_label;
use crate::config::load;

/// Ask on stdin and write `path`.
pub fn run(path: &Path) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    conduct(&mut input, &mut output, path, Path::new(LIBRARY))
}

/// Saved characters. Not a game: the wizard reads and writes this file only.
const LIBRARY: &str = "characters.json";

fn conduct(
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    path: &Path,
    library_path: &Path,
) -> Result<(), String> {
    let mut term = Term { input, output };
    term.say(
        "\
This writes a config for one day of the game.
A config is the public rules, plus who controls each seat.
Type ? when a question uses a word you have not met. On a numbered list, ? 2 explains item 2.
Press enter to take the answer in brackets. Type quit to stop without writing a file.
",
    )?;

    let players = term.number(
        "How many players sit at the table?",
        3,
        3,
        64,
        "\
The table needs at least 3 players, and at most 64.
Every legal roster has exactly one demon and at least as many Good seats as Evil.
A larger table makes a level-k seat slow, because it searches more claims and more ballots.",
    )? as usize;
    let enumerated = term.menu(
        "How should the list of possible rosters be built?",
        "\
A roster is one way to assign characters to seats. The list of rosters is public. The dealt roster is private.
One demon sits in every roster. Good is never outnumbered by Evil.",
        &[
            Choice {
                label: "Every legal way to seat the characters",
                more: "The game tries every assignment of your characters onto the seats, then keeps a roster only when it has exactly one demon and at least as many Good seats as Evil. You do not type the rows. This is the usual first game.",
            },
            Choice {
                label: "I will type each roster",
                more: "You list only the seatings that are allowed. Each row is a character for P1, then P2, and so on. A repeated character, a missing demon, two demons, or more Evil than Good is rejected.",
            },
        ],
        0,
    )? == 0;

    term.say(
        "\
A character is a name, a team, and a private yes/no fact called a predicate.
Good wants the score high. Evil wants it low.
The demon is an Evil character. If that player is executed, Good wins at once and there is no murder.
Every roster seats exactly one demon. \"Always true\" means the character learns nothing from the predicate.
A predicate may name a character you have not created yet. You have to create them before this list can finish.
Saved characters live in characters.json. That file is not a game. A later wizard run can pick from it.
",
    )?;

    let mut library = load_library(library_path)?;
    let mut characters = Vec::new();
    loop {
        if characters.len() < players {
            term.say(&format!(
                "Character {} of at least {players}.",
                characters.len() + 1
            ))?;
        }
        let (draft, created) = term.choose_character(players, &characters, &library)?;
        if created {
            remember(&mut library, &draft);
            save_library(library_path, &library)?;
            term.say(&format!(
                "Saved {} to {}.",
                draft.name,
                library_path.display()
            ))?;
        }
        characters.push(draft);
        let missing = missing_names(&characters);
        if !missing.is_empty() {
            term.say(&format!(
                "These predicates name characters you have not created yet: {}.\nCreate them before the list can be finished.",
                missing.join(", ")
            ))?;
            continue;
        }
        if characters.len() < players {
            continue;
        }
        if enumerated {
            match preview(players, &characters, None) {
                Ok(game) => {
                    term.say(&format!(
                        "There are {} legal rosters with these characters.",
                        game.rosters.len()
                    ))?;
                    if !term.yes("Add another character?", false, ADD_CHARACTER)? {
                        break;
                    }
                }
                Err(err) => term.say(&format!("{err}\n{}", pool_hint(players, &characters)))?,
            }
        } else if !term.yes("Add another character?", false, ADD_CHARACTER)? {
            break;
        }
    }

    let rows = if enumerated {
        None
    } else {
        Some(term.rows(players, &characters)?)
    };
    let game = preview(players, &characters, rows.as_deref())?;
    term.say(&format!("This game has {} rosters.", game.rosters.len()))?;
    let roster = term.roster(&game)?;
    let plans = term.plans(players)?;
    let seed = term.number(
        "Seed for the shuffle",
        1,
        0,
        u32::MAX,
        "\
The seed picks the dealt roster when you chose a random deal, and which speaker is heard when several seats talk at once.
The same seed deals the same game. Any number is fine. 1 is a fine start.",
    )?;
    let stage_cap = term.number(
        "How many talk rounds before the day stops with no vote?",
        32,
        0,
        10_000,
        "\
Each round, every seat submits silence or a claim, and one claim is drawn.
The day moves on to the vote once nobody will speak again. A human does that by typing d.
Until then, a silent round does not end the day. The cap is the stop if that never happens.
32 is enough for a short table. Level 2 and above can spend a long time inside one round, separate from this cap.",
    )?;

    let text = serde_json::to_string_pretty(&document(
        seed,
        stage_cap,
        players,
        enumerated,
        rows.as_deref(),
        &characters,
        roster,
        &plans,
    ))
    .map_err(|err| format!("config: {err}"))?
        + "\n";
    load(&text)?;
    if path.exists()
        && !term.yes(
            &format!("{} already exists. Overwrite it?", path.display()),
            false,
            "No leaves the old file as it is.",
        )?
    {
        term.say("Left the file unchanged.")?;
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("{}: {err}", parent.display()))?;
        }
    }
    std::fs::write(path, &text).map_err(|err| format!("{}: {err}", path.display()))?;
    term.say(&format!(
        "\
Wrote {}.
Start the day with:
  cargo run -p play -- {}
Each watched seat, including every human, gets a line to paste into another terminal.
",
        path.display(),
        path.display()
    ))?;
    Ok(())
}

const ADD_CHARACTER: &str = "\
More characters mean more ways to seat the table, when the roster list is built for you.
You can also add a character you will name in a predicate, such as the demon a townsfolk might point at.";

struct CharacterDraft {
    name: String,
    alignment: Alignment,
    demon: bool,
    predicate: Pred,
}

enum RosterChoice {
    Random,
    Fixed(usize),
}

struct Plan {
    play: PlayKind,
    watch: bool,
    step: bool,
    attributes_silent: bool,
}

struct Plans {
    by_role: bool,
    plans: Vec<Plan>,
}

enum PlayKind {
    Human,
    Level0Speak,
    Level0Silent,
    Level(u32),
    Cover,
    Reply,
    DemonSupport,
    Respond,
    Focal,
    Diagnose,
    Mirror,
    Margin,
    Stub,
}

enum Pred {
    True,
    False,
    Demon(i32),
    Align(i32, Alignment),
    Seat(i32, String),
    InPlay(String),
    Parity { of: &'static str, even: bool },
    Not(Box<Pred>),
    And(Vec<Pred>),
    Or(Vec<Pred>),
}

struct Term<'a> {
    input: &'a mut dyn BufRead,
    output: &'a mut dyn Write,
}

struct Choice {
    label: &'static str,
    more: &'static str,
}

enum Line {
    Empty,
    Quit,
    Help(Option<usize>),
    Text(String),
}

impl Term<'_> {
    fn say(&mut self, text: &str) -> Result<(), String> {
        writeln!(self.output, "{text}").map_err(|err| format!("output: {err}"))?;
        self.output.flush().map_err(|err| format!("output: {err}"))
    }

    fn yes(&mut self, label: &str, default: bool, help: &str) -> Result<bool, String> {
        let word = if default { "y" } else { "n" };
        loop {
            let answer = self.ask(&format!("{label} (y/n)"), Some(word), help)?;
            match answer.to_ascii_lowercase().as_str() {
                "y" | "yes" => return Ok(true),
                "n" | "no" => return Ok(false),
                _ => self.say("Answer y or n.")?,
            }
        }
    }

    fn number(
        &mut self,
        label: &str,
        default: u32,
        low: u32,
        high: u32,
        help: &str,
    ) -> Result<u32, String> {
        let shown = default.to_string();
        loop {
            let answer = self.ask(label, Some(&shown), help)?;
            match answer.parse::<u32>() {
                Ok(value) if (low..=high).contains(&value) => return Ok(value),
                _ => self.say(&format!("Enter a whole number from {low} to {high}."))?,
            }
        }
    }

    fn menu(
        &mut self,
        title: &str,
        help: &str,
        choices: &[Choice],
        default: usize,
    ) -> Result<usize, String> {
        loop {
            self.say(title)?;
            for (index, choice) in choices.iter().enumerate() {
                self.say(&format!("  {}. {}", index + 1, choice.label))?;
            }
            let shown = (default + 1).to_string();
            writeln!(
                self.output,
                "Choice [{shown}]  (? for more, ? 2 for one item)"
            )
            .map_err(|err| format!("output: {err}"))?;
            write!(self.output, "> ").map_err(|err| format!("output: {err}"))?;
            self.output
                .flush()
                .map_err(|err| format!("output: {err}"))?;
            match self.read()? {
                Line::Empty => return Ok(default),
                Line::Quit => return Err(cancelled()),
                Line::Help(None) => self.say(help)?,
                Line::Help(Some(picked)) => match choices.get(picked.wrapping_sub(1)) {
                    Some(choice) => self.say(choice.more)?,
                    None => self.say(&format!(
                        "Use a number from 1 to {}, for example ? 1.",
                        choices.len()
                    ))?,
                },
                Line::Text(answer) => match answer.parse::<usize>() {
                    Ok(picked) if (1..=choices.len()).contains(&picked) => return Ok(picked - 1),
                    _ => self.say(&format!("Enter a number from 1 to {}.", choices.len()))?,
                },
            }
        }
    }

    fn ask(&mut self, label: &str, default: Option<&str>, help: &str) -> Result<String, String> {
        loop {
            match default {
                Some(default) => writeln!(self.output, "{label} [{default}]  (? for more)")
                    .map_err(|err| format!("output: {err}"))?,
                None => writeln!(self.output, "{label}  (? for more)")
                    .map_err(|err| format!("output: {err}"))?,
            }
            write!(self.output, "> ").map_err(|err| format!("output: {err}"))?;
            self.output
                .flush()
                .map_err(|err| format!("output: {err}"))?;
            match self.read()? {
                Line::Empty => match default {
                    Some(default) => return Ok(default.to_string()),
                    None => self.say("Enter a value, or ? for more.")?,
                },
                Line::Quit => return Err(cancelled()),
                Line::Help(_) => self.say(help)?,
                Line::Text(text) => return Ok(text),
            }
        }
    }

    fn read(&mut self) -> Result<Line, String> {
        let mut line = String::new();
        let n = self
            .input
            .read_line(&mut line)
            .map_err(|err| format!("input: {err}"))?;
        if n == 0 {
            return Err("input ended before the wizard finished. Nothing was written.".to_string());
        }
        let line = line.trim();
        if line.is_empty() {
            return Ok(Line::Empty);
        }
        if line == "quit" {
            return Ok(Line::Quit);
        }
        if line == "?" || line == "help" || line == "more" {
            return Ok(Line::Help(None));
        }
        if let Some(rest) = line.strip_prefix('?').or_else(|| line.strip_prefix("help")) {
            let rest = rest.trim();
            if let Ok(number) = rest.parse::<usize>() {
                return Ok(Line::Help(Some(number)));
            }
        }
        Ok(Line::Text(line.to_string()))
    }

    fn choose_character(
        &mut self,
        players: usize,
        game: &[CharacterDraft],
        library: &[Value],
    ) -> Result<(CharacterDraft, bool), String> {
        let available: Vec<usize> = library
            .iter()
            .enumerate()
            .filter(|(_, value)| {
                let name = value.get("name").and_then(Value::as_str).unwrap_or("");
                !name.is_empty() && !game.iter().any(|character| character.name == name)
            })
            .map(|(index, _)| index)
            .collect();
        if !available.is_empty() {
            let source = self.menu(
                "Where does this character come from?",
                "The saved list is characters.json. It is shared by later wizard runs and is not itself a game. Creating a character appends it there.",
                &[
                    Choice {
                        label: "Use one from the saved list",
                        more: "Copy a character you already built. Its team, demon flag, and predicate come along. If the predicate names someone who is not in this game yet, you still have to add them.",
                    },
                    Choice {
                        label: "Create a new one and save it",
                        more: "You will be asked for the name, team, and predicate. The result is written to characters.json.",
                    },
                ],
                0,
            )?;
            if source == 0 {
                self.say("Saved characters:")?;
                for (shown, index) in available.iter().enumerate() {
                    let name = library[*index]
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("?");
                    self.say(&format!("  {}. {name}", shown + 1))?;
                }
                let pick = self.number(
                    "Which saved character?",
                    1,
                    1,
                    available.len() as u32,
                    "The number from the list just printed.",
                )? as usize;
                let draft = draft_from_value(&library[available[pick - 1]])?;
                return Ok((draft, false));
            }
        }
        let saved = library_names(library);
        Ok((self.character(players, game, &saved)?, true))
    }

    fn character(
        &mut self,
        players: usize,
        earlier: &[CharacterDraft],
        saved: &[String],
    ) -> Result<CharacterDraft, String> {
        let name = loop {
            let name = self.ask(
                "Character name",
                None,
                "A short unique name, such as D or Imp. Later predicates and rosters use this spelling. A new name is saved to characters.json.",
            )?;
            if earlier.iter().any(|character| character.name == name) {
                self.say(&format!("{name} is already in this game."))?;
                continue;
            }
            if saved.iter().any(|found| found == &name)
                && !self.yes(
                    &format!("{name} is already in the saved list. Replace that entry?"),
                    true,
                    "Yes overwrites the saved character with what you enter now. No lets you pick a different name.",
                )?
            {
                continue;
            }
            if name.contains(',') || name.chars().any(char::is_whitespace) {
                self.say("Use a single word, with no spaces or commas.")?;
                continue;
            }
            break name;
        };
        let alignment = if self.menu(
            "Which team is this character on?",
            "Good scores the game score. Evil scores one minus that. A demon has to be Evil.",
            &[
                Choice {
                    label: "Good",
                    more: "Good wins by executing the demon, or by still being a majority of the living players after the murder.",
                },
                Choice {
                    label: "Evil",
                    more: "Evil wins by keeping the demon alive and then outnumbering living Good. The demon is one of these characters.",
                },
            ],
            0,
        )? == 0
        {
            Alignment::Good
        } else {
            Alignment::Evil
        };
        let demon = alignment == Alignment::Evil
            && self.yes(
                &format!("Is {name} the demon?"),
                false,
                "\
The demon is executed, or not. Execution of the demon ends the day at once, score 1, with no murder.
Every roster includes exactly one demon character. Other Evil characters are minions: they know who the demon is, and the demon knows them.",
            )?;
        let mut names: Vec<String> = earlier
            .iter()
            .map(|character| character.name.clone())
            .chain(saved.iter().cloned())
            .collect();
        if !names.iter().any(|found| found == &name) {
            names.push(name.clone());
        }
        let predicate = self.predicate(players, &names)?;
        Ok(CharacterDraft {
            name,
            alignment,
            demon,
            predicate,
        })
    }

    fn predicate(&mut self, players: usize, names: &[String]) -> Result<Pred, String> {
        match self.menu(
            "What private fact is this character told?",
            "\
The predicate is true or false in each roster. The character is told which, and nothing else about why.
Always true means the bit never separates one roster from another.
A seat in the fact is counted from this character, around the table: 0 is their own seat, 1 is the next player, -1 is the one before. It is not a fixed P1 or P2.
A character name can be one you have not created yet. The list cannot finish until that character exists.",
            PREDICATE_CHOICES,
            0,
        )? {
            0 => Ok(Pred::True),
            1 => Ok(Pred::False),
            2 => Ok(Pred::Demon(self.offset()?)),
            3 => {
                let seat = self.offset()?;
                let good = self.menu(
                    "Which team?",
                    "Good or Evil, as a fact about that seat in the dealt roster. Being Evil is not the same as being the demon.",
                    &[
                        Choice {
                            label: "Good",
                            more: "The predicate holds when that seat's character is Good.",
                        },
                        Choice {
                            label: "Evil",
                            more: "The predicate holds when that seat's character is Evil. A minion is Evil and is not the demon.",
                        },
                    ],
                    0,
                )? == 0;
                Ok(Pred::Align(
                    seat,
                    if good { Alignment::Good } else { Alignment::Evil },
                ))
            }
            4 => Ok(Pred::Seat(self.offset()?, self.character_name(names)?)),
            5 => Ok(Pred::Not(Box::new(self.predicate(players, names)?))),
            6 => Ok(Pred::And(self.parts(players, names)?)),
            7 => Ok(Pred::Or(self.parts(players, names)?)),
            8 => Ok(Pred::InPlay(self.character_name(names)?)),
            _ => self.parity(),
        }
    }

    fn parity(&mut self) -> Result<Pred, String> {
        let of = match self.menu(
            "Which number?",
            "Even and odd use ordinary counting for how many players are on a team. The demon's seat number uses the table's own numbering: the first seat is 0, so that seat is even and the next one is odd.",
            &[
                Choice {
                    label: "How many players are Evil",
                    more: "The count of Evil seats in the dealt roster, including the demon. One Evil is odd. Two is even.",
                },
                Choice {
                    label: "How many players are Good",
                    more: "The count of Good seats in the dealt roster. Two Good is even.",
                },
                Choice {
                    label: "The demon's seat number",
                    more: "The first seat is 0, which is even. The next seat is 1, which is odd. This is not the label P1: P1 is seat 0.",
                },
            ],
            0,
        )? {
            0 => "evil",
            1 => "good",
            _ => "demon",
        };
        let even = self.menu(
            "Even or odd?",
            "Even is 0, 2, 4, and so on. Odd is 1, 3, 5, and so on.",
            &[
                Choice {
                    label: "Even",
                    more: "0, 2, 4, …",
                },
                Choice {
                    label: "Odd",
                    more: "1, 3, 5, …",
                },
            ],
            0,
        )? == 0;
        Ok(Pred::Parity { of, even })
    }

    fn parts(&mut self, players: usize, names: &[String]) -> Result<Vec<Pred>, String> {
        let mut parts = Vec::new();
        loop {
            self.say(&format!("Part {}.", parts.len() + 1))?;
            parts.push(self.predicate(players, names)?);
            if parts.len() >= 2
                && !self.yes(
                    "Add another part?",
                    false,
                    "And means every part holds. Or means at least one holds. Two parts are enough for most facts.",
                )?
            {
                break;
            }
            if parts.len() == 1 {
                self.say("A combination needs at least two parts.")?;
            }
        }
        Ok(parts)
    }

    fn offset(&mut self) -> Result<i32, String> {
        loop {
            let answer = self.ask(
                "How many seats around the table from this character?",
                Some("1"),
                "\
0 is this character's own seat. 1 is the next player. -1 is the player before them.
The table is a circle, so the count wraps. On a 5-player table, 4 and -1 are the same neighbor.
Do not type P1 or P2. Those are fixed seats, and this fact has to follow the character wherever they are dealt.",
            )?;
            if answer.starts_with('P') || answer.starts_with('p') {
                self.say(
                    "Don't use a seat label. Use 0 for this character, 1 for the next player, or -1 for the previous one.",
                )?;
                continue;
            }
            match answer.parse::<i32>() {
                Ok(offset) => return Ok(offset),
                Err(_) => self.say("Enter a whole number, such as 0, 1, or -1.")?,
            }
        }
    }

    fn character_name(&mut self, names: &[String]) -> Result<String, String> {
        if names.is_empty() {
            self.say("No characters have been created yet. Type a name you will create before finishing.")?;
        } else {
            self.say("Characters so far (you may also type a name you will create later):")?;
            for name in names {
                self.say(&format!("  {name}"))?;
            }
        }
        loop {
            let answer = self.ask(
                "Which character?",
                None,
                "Type a name. If that character does not exist yet, create them before this list is finished. The wizard will stop you if you forget.",
            )?;
            if answer.contains(',') || answer.chars().any(char::is_whitespace) {
                self.say("Use a single word, with no spaces or commas.")?;
                continue;
            }
            if !names.iter().any(|name| name == &answer) {
                self.say(&format!(
                    "{answer} is not created yet. Create {answer} before the character list is finished."
                ))?;
            }
            return Ok(answer);
        }
    }

    fn rows(
        &mut self,
        players: usize,
        characters: &[CharacterDraft],
    ) -> Result<Vec<Vec<String>>, String> {
        self.say(
            "\
Type one roster per line: character names from P1 onward, separated by commas or spaces.
Example: D, X, Y
",
        )?;
        let mut rows = Vec::new();
        loop {
            let line = self.ask(
                &format!("Roster {}", rows.len()),
                None,
                "One character per seat, starting at P1. Names must be characters you already entered. The row needs one demon, no repeats, and Good at least equaling Evil.",
            )?;
            match parse_row(&line, players, characters) {
                Ok(row) => {
                    self.say(&format!("Kept roster {}: {}.", rows.len(), row.join(", ")))?;
                    rows.push(row);
                }
                Err(err) => {
                    self.say(&err)?;
                    continue;
                }
            }
            if !self.yes(
                "Add another roster?",
                false,
                "The dealt roster is drawn from the rows you keep. One row is a legal game. More rows are a larger public list.",
            )? {
                break;
            }
        }
        Ok(rows)
    }

    fn roster(&mut self, game: &StaticGame) -> Result<RosterChoice, String> {
        let random = self.menu(
            "Which roster is dealt?",
            "Random draws one roster uniformly from the legal list. A fixed id deals that same seating every time you run this file, which is how you replay a day. The seed still chooses which speaker is heard.",
            &[
                Choice {
                    label: "Draw one at random",
                    more: "Each legal roster is equally likely. You will not know which one was dealt. That is the real game.",
                },
                Choice {
                    label: "Always deal the same roster",
                    more: "You pick an id. The day is then the same seating every run. Type ? at the next question to print the rows.",
                },
            ],
            0,
        )? == 0;
        if random {
            return Ok(RosterChoice::Random);
        }
        let last = game.rosters.len() - 1;
        loop {
            let answer = self.ask(
                &format!("Roster id, from 0 to {last}"),
                Some("0"),
                &roster_catalog(game),
            )?;
            match answer.parse::<usize>() {
                Ok(index) if index < game.rosters.len() => return Ok(RosterChoice::Fixed(index)),
                _ => self.say(&format!("Enter a whole number from 0 to {last}."))?,
            }
        }
    }

    fn plans(&mut self, players: usize) -> Result<Plans, String> {
        let by_role = self.menu(
            "Who should be assigned a controller?",
            "\
A controller is the strategy, or the human, that picks talk, the vote, and the murder.
By seat, you choose P1's controller before the deal, so that seat might be the demon or not.
By role, the demon, the other Evil seats, and the Good seats are filled in after the roster is dealt. That is how you play whoever the demon is, without knowing the seat.",
            &[
                Choice {
                    label: "One controller per seat, before the deal",
                    more: "P1 is the first controller, P2 the second, and so on. The same controller is that seat no matter which character they draw.",
                },
                Choice {
                    label: "By role, after the deal",
                    more: "Three controllers: the demon, every other Evil seat, and every Good seat. A game with no minion still stores the other-Evil controller. It is used only on a roster that has one.",
                },
            ],
            0,
        )? == 1;
        let count = if by_role { 3 } else { players };
        let mut plays = Vec::new();
        for index in 0..count {
            let title = if by_role {
                format!(
                    "Who plays {}?",
                    ["the demon", "the other Evil seats", "the Good seats"][index]
                )
            } else {
                format!("Who plays {}?", seat_label(PlayerId(index as u16)))
            };
            plays.push(self.play_kind(&title)?);
        }
        let any_human = plays.iter().any(|play| matches!(play, PlayKind::Human));
        let mut plans = Vec::new();
        for (index, play) in plays.into_iter().enumerate() {
            let (watch, step) = if matches!(play, PlayKind::Human) {
                (true, false)
            } else {
                let who = plan_name(by_role, index);
                let watch = self.yes(
                    &format!("Open a terminal for {who}?"),
                    any_human,
                    "The terminal shows that seat's private information and the action it chose. Other seats do not see it. You use it to watch a bot. A human always has one.",
                )?;
                let step = self.yes(
                    "Wait for Enter before this bot submits?",
                    watch,
                    "The bot has already chosen. Enter confirms that choice and does not change it. The day waits, so the bot does not finish while you are still reading. Saying yes opens a terminal even if you just said no.",
                )?;
                (watch || step, step)
            };
            plans.push(Plan {
                play,
                watch,
                step,
                attributes_silent: false,
            });
        }
        let silent = self.menu(
            "When a seat updates what it believes, what does it assume the others do?",
            "\
Beliefs are not filled by the moves that were actually played.
They are filled by a stand-in policy. The usual stand-in is: each seat announces the rosters its own information still allows, once.
A sentence that stand-in would not have said is off the path it expected. If some roster still fits the sentence, the others drop out. If none do, the old beliefs stay.
The stand-in has to be level 0. A level-k stand-in would run a fresh search on every belief update.",
            &[
                Choice {
                    label: "They announce their own information, once",
                    more: "Level 0, the version that speaks. This is the default, and the one the written strategies were looked at against.",
                },
                Choice {
                    label: "They stay silent",
                    more: "Level 0, the quiet version. Listeners then treat a seat that could have spoken, and did not, as information.",
                },
            ],
            0,
        )? == 1;
        if self.yes(
            "Use that assumption for every seat?",
            true,
            "No asks again for each controller. Yes is the right answer until you are comparing two belief models.",
        )? {
            for plan in &mut plans {
                plan.attributes_silent = silent;
            }
        } else {
            for (index, plan) in plans.iter_mut().enumerate() {
                plan.attributes_silent = self.menu(
                    &format!("What does {} assume?", plan_name(by_role, index)),
                    "The same choice as above, for this controller only.",
                    &[
                        Choice {
                            label: "Others announce their information",
                            more: "Level 0 that speaks.",
                        },
                        Choice {
                            label: "Others stay silent",
                            more: "Level 0 that never speaks.",
                        },
                    ],
                    usize::from(silent),
                )? == 1;
            }
        }
        Ok(Plans { by_role, plans })
    }

    fn play_kind(&mut self, title: &str) -> Result<PlayKind, String> {
        Ok(match self.menu(title, STRATEGY_HELP, STRATEGIES, 0)? {
            0 => PlayKind::Human,
            1 => PlayKind::Level0Speak,
            2 => PlayKind::Level0Silent,
            3 => {
                let depth = self.number(
                    "How deep is the search? 1 assumes the others are level 0",
                    1,
                    1,
                    6,
                    "Level 1 plans against a room that announces its information and votes the most likely demon. Level 2 plans against a room of level 1, and is much slower. Higher depths answer a conversation the table may not be having.",
                )?;
                if depth >= 2 {
                    self.say("Depth 2 and above can take a long time on each thing it says.")?;
                }
                PlayKind::Level(depth)
            }
            4 => PlayKind::Cover,
            5 => PlayKind::Reply,
            6 => PlayKind::DemonSupport,
            7 => PlayKind::Respond,
            8 => PlayKind::Focal,
            9 => PlayKind::Diagnose,
            10 => PlayKind::Mirror,
            11 => PlayKind::Margin,
            _ => PlayKind::Stub,
        })
    }
}

const PREDICATE_CHOICES: &[Choice] = &[
    Choice {
        label: "Always true — they learn nothing from it",
        more: "The fact holds in every roster. Hearing it does not rule a seating out. This is the right choice when the character's only secret is their name and team.",
    },
    Choice {
        label: "Always false",
        more: "The fact holds in no roster. The character is told that. They learn that the predicate rules everybody out.",
    },
    Choice {
        label: "Some seat is the demon",
        more: "True in the rosters where that seat's character is the demon. A townsfolk fact of this shape is \"P1 is the demon\".",
    },
    Choice {
        label: "Some seat is Good, or some seat is Evil",
        more: "True when that seat's character has that team. Being Evil is not the same as being the demon. A minion is Evil and is not the demon.",
    },
    Choice {
        label: "Some seat is a specific character",
        more: "True when that seat holds that name. The character has to be one you have already entered.",
    },
    Choice {
        label: "The opposite of another fact",
        more: "Not. You describe one fact, and this predicate is true exactly when that fact is false.",
    },
    Choice {
        label: "Both of two facts",
        more: "And. You describe two or more facts. The predicate is true only when all of them are.",
    },
    Choice {
        label: "Either of two facts",
        more: "Or. You describe two or more facts. The predicate is true when at least one of them is.",
    },
    Choice {
        label: "A specific character is in play",
        more: "True in the rosters that seat that character, and false in the ones that leave them out. The name can be someone you will create later.",
    },
    Choice {
        label: "A number is even or odd",
        more: "The number of Evil players, the number of Good players, or the demon's seat number. The first seat is 0, so that seat is even and the next seat is odd.",
    },
];

const STRATEGY_HELP: &str = "\
A strategy picks what the seat says, who they vote for, and, if they are the demon and survive the vote, who they kill.
You, at a terminal, type those yourself. s is silence for one round. d is silence for the rest of the day, which is what reaches the vote. say is a claim.
The others choose by themselves. Type ? and a number for what that one actually does.
What a seat assumes about the others is a later question. It is not the same as the strategy you pick here.";

const STRATEGIES: &[Choice] = &[
    Choice {
        label: "You, at a terminal",
        more: "You see your character, whether your predicate holds, and the demon if you are Evil. s passes one round. d stays silent from then on, which lets the day reach the vote. say sends a claim, such as \"demon P2\" or \"cell\" for the rosters your own info still allows.",
    },
    Choice {
        label: "Level 0, and they announce their info",
        more: "Once, they say the set of rosters their private information still allows. Then they stay silent. They vote for the single seat most likely to be the demon. The demon kills the living non-demon who looks most Good.",
    },
    Choice {
        label: "Level 0, and they stay silent",
        more: "They never speak. A listener who expected an announcement treats the quiet as news. The seat still votes for the likeliest demon, from whatever beliefs it has.",
    },
    Choice {
        label: "Level-k: they plan against a simpler room",
        more: "They search for the action that scores best if every other seat is one level simpler. Level 1's picture of the room is level 0 that announces its info. The search covers a short list of claims, not every possible sentence. Depth 2 and above is slow, and it is the right plan only when the table really is one level down.",
    },
    Choice {
        label: "Cover: Evil points at one shared frame",
        more: "Evil names the lowest seat who is not the demon, says the rosters where that seat is the demon, and votes for them. Good seats on this same strategy announce their info and vote like level 0. Level-0 listeners do not believe the frame, because it is not the announcement they expected.",
    },
    Choice {
        label: "Reply: contradict a claim your info rules out",
        more: "If a public claim misses this seat's information, they say the rosters where that is so. Otherwise they announce their info, like level 0. The vote stays the level-0 vote, so the extra sentence does not by itself change their ballot.",
    },
    Choice {
        label: "Demon support: approve everyone who might be the demon",
        more: "They stay silent, then vote for every seat who is the demon in some roster they still consider. That avoids being the vote that executes a townsfolk, and it can also withhold the vote that would have executed the demon. A tie executes nobody.",
    },
    Choice {
        label: "Respond: announce your info, then pick the best ballot",
        more: "They say their info, like level 0, and then score every possible set of votes. They guess the other seats are voting for a single likeliest demon. Good takes the ballot with the highest expected score. Evil takes the lowest. A tie is an empty ballot.",
    },
    Choice {
        label: "Focal: follow the name the announcements agree on",
        more: "Good announces its info, then contradicts a claim that info rules out. Evil announces one of its own possible cells, chosen so the public name is rarely the demon. The vote follows the seat those surviving announcements point at. Evil votes elsewhere only when that name is the demon.",
    },
    Choice {
        label: "Diagnose: trust the story with the fewest liars",
        more: "Each seat announces its info once. A roster is charged one liar per speaker whose claim misses it. The vote uses the rosters, inside this seat's info, with the fewest liars. Good approves the demon that count names. Two demons, on a one-evil table, break toward the lower seat number. Evil does not follow that key.",
    },
    Choice {
        label: "Mirror: Evil commits to one shared false roster",
        more: "Good announces its info. Evil all describe the same other roster, the one that moves the demon and leaves every other seat's private info unchanged. Good votes the demon only when their own info has already ruled the other worlds out. Otherwise a knowing Good abstains, so one vote cannot force the execution.",
    },
    Choice {
        label: "Margin: keep every roster close to the best score",
        more: "Good refutes a claim their info rules out, and otherwise announces their info once. Evil names the same shared mirror roster as Mirror. A broadcast adds one point to each roster it contains, and a claim that is not a cell still counts. The vote uses every roster close to the best score. Silence widens that band and does not name a demon. Good approves the demon only when the whole band names that seat. Otherwise they approve the lowest seat who is Evil throughout the band, or nobody. Evil never approves the demon.",
    },
    Choice {
        label: "Stub: silence, no votes, a fixed kill",
        more: "They say nothing, approve nobody, and the demon kills the lowest living seat other than itself. It does not read the table or the transcript. Useful as an empty chair, not as an opponent.",
    },
];

fn missing_names(characters: &[CharacterDraft]) -> Vec<String> {
    let mut missing = Vec::new();
    for character in characters {
        let mut referenced = Vec::new();
        character.predicate.names(&mut referenced);
        for name in referenced {
            if !characters.iter().any(|found| found.name == name) && !missing.contains(&name) {
                missing.push(name);
            }
        }
    }
    missing
}

fn load_library(path: &Path) -> Result<Vec<Value>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let file: LibraryFile =
        serde_json::from_str(&text).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(file.characters)
}

fn save_library(path: &Path, characters: &[Value]) -> Result<(), String> {
    let mut file = Map::new();
    file.insert("characters".into(), Value::Array(characters.to_vec()));
    let text = serde_json::to_string_pretty(&Value::Object(file))
        .map_err(|err| format!("characters: {err}"))?
        + "\n";
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("{}: {err}", parent.display()))?;
        }
    }
    std::fs::write(path, text).map_err(|err| format!("{}: {err}", path.display()))
}

fn remember(library: &mut Vec<Value>, character: &CharacterDraft) {
    let value = character.to_json();
    if let Some(found) = library
        .iter_mut()
        .find(|saved| saved.get("name").and_then(Value::as_str) == Some(character.name.as_str()))
    {
        *found = value;
    } else {
        library.push(value);
    }
}

fn library_names(library: &[Value]) -> Vec<String> {
    library
        .iter()
        .filter_map(|value| {
            value
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

fn draft_from_value(value: &Value) -> Result<CharacterDraft, String> {
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "a saved character has no name".to_string())?
        .to_string();
    let alignment = match value.get("alignment").and_then(Value::as_str) {
        Some(text) if text.eq_ignore_ascii_case("good") => Alignment::Good,
        Some(text) if text.eq_ignore_ascii_case("evil") => Alignment::Evil,
        _ => return Err(format!("{name} has no team")),
    };
    let demon = value
        .get("demon")
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{name} does not say whether they are the demon"))?;
    let predicate = pred_from_value(
        value
            .get("predicate")
            .ok_or_else(|| format!("{name} has no predicate"))?,
    )?;
    Ok(CharacterDraft {
        name,
        alignment,
        demon,
        predicate,
    })
}

fn pred_from_value(value: &Value) -> Result<Pred, String> {
    if let Some(flag) = value.as_bool() {
        return Ok(if flag { Pred::True } else { Pred::False });
    }
    let object = value
        .as_object()
        .ok_or_else(|| "a predicate must be true, false, or an object".to_string())?;
    if let Some(offset) = object.get("demon").and_then(Value::as_i64) {
        return Ok(Pred::Demon(
            i32::try_from(offset).map_err(|_| format!("offset {offset} is too large"))?,
        ));
    }
    if object.get("demon").and_then(Value::as_str).is_some() {
        return Err(
            "this saved predicate uses a fixed seat. Recreate it with 0, 1, or -1.".to_string(),
        );
    }
    if let Some(align) = object.get("align").and_then(Value::as_array) {
        if align.len() == 2 {
            if let Some(offset) = align[0].as_i64() {
                let team = align[1].as_str().unwrap_or("");
                let alignment = if team.eq_ignore_ascii_case("good") {
                    Alignment::Good
                } else if team.eq_ignore_ascii_case("evil") {
                    Alignment::Evil
                } else {
                    return Err(format!("unknown team {team}"));
                };
                return Ok(Pred::Align(
                    i32::try_from(offset).map_err(|_| format!("offset {offset} is too large"))?,
                    alignment,
                ));
            }
        }
    }
    if let Some(seat) = object.get("seat").and_then(Value::as_array) {
        if seat.len() == 2 {
            if let (Some(offset), Some(name)) = (seat[0].as_i64(), seat[1].as_str()) {
                return Ok(Pred::Seat(
                    i32::try_from(offset).map_err(|_| format!("offset {offset} is too large"))?,
                    name.to_string(),
                ));
            }
        }
    }
    if let Some(name) = object.get("in_play").and_then(Value::as_str) {
        return Ok(Pred::InPlay(name.to_string()));
    }
    if let Some(which) = object.get("even").and_then(Value::as_str) {
        return Ok(Pred::Parity {
            of: parity_word(which)?,
            even: true,
        });
    }
    if let Some(which) = object.get("odd").and_then(Value::as_str) {
        return Ok(Pred::Parity {
            of: parity_word(which)?,
            even: false,
        });
    }
    if let Some(inner) = object.get("not") {
        return Ok(Pred::Not(Box::new(pred_from_value(inner)?)));
    }
    if let Some(parts) = object.get("and").and_then(Value::as_array) {
        return Ok(Pred::And(pred_list(parts)?));
    }
    if let Some(parts) = object.get("or").and_then(Value::as_array) {
        return Ok(Pred::Or(pred_list(parts)?));
    }
    Err("that saved predicate is not one this wizard can reuse".to_string())
}

fn pred_list(parts: &[Value]) -> Result<Vec<Pred>, String> {
    parts.iter().map(pred_from_value).collect()
}

fn parity_word(text: &str) -> Result<&'static str, String> {
    match text.to_ascii_lowercase().as_str() {
        "evil" => Ok("evil"),
        "good" => Ok("good"),
        "demon" => Ok("demon"),
        other => Err(format!("parity must be evil, good, or demon, not {other}")),
    }
}

#[derive(serde::Deserialize)]
struct LibraryFile {
    characters: Vec<Value>,
}

fn plan_name(by_role: bool, index: usize) -> String {
    if by_role {
        ["the demon", "the other Evil seats", "the Good seats"][index].to_string()
    } else {
        seat_label(PlayerId(index as u16))
    }
}

fn cancelled() -> String {
    "wizard cancelled. Nothing was written.".to_string()
}

fn parse_row(
    line: &str,
    players: usize,
    characters: &[CharacterDraft],
) -> Result<Vec<String>, String> {
    let names: Vec<String> = line
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    if names.len() != players {
        return Err(format!(
            "That row has {} names, and the table has {players}.",
            names.len()
        ));
    }
    let mut seen = Vec::new();
    let mut demons = 0;
    let mut good = 0;
    let mut evil = 0;
    for name in &names {
        let Some(character) = characters.iter().find(|character| character.name == *name) else {
            return Err(format!("{name} is not one of the characters."));
        };
        if seen.contains(name) {
            return Err(format!(
                "{name} is seated twice. A roster seats each character at most once."
            ));
        }
        seen.push(name.clone());
        if character.demon {
            demons += 1;
        }
        match character.alignment {
            Alignment::Good => good += 1,
            Alignment::Evil => evil += 1,
        }
    }
    if demons != 1 {
        return Err(format!(
            "That row has {demons} demons. It needs exactly one."
        ));
    }
    if good < evil {
        return Err(format!(
            "That row has {good} Good and {evil} Evil. Good has to be at least equal."
        ));
    }
    Ok(names)
}

fn pool_hint(players: usize, characters: &[CharacterDraft]) -> String {
    let demons = characters
        .iter()
        .filter(|character| character.demon)
        .count();
    let good = characters
        .iter()
        .filter(|character| character.alignment == Alignment::Good)
        .count();
    let evil = characters.len() - good;
    format!(
        "So far: {demons} demon characters, {good} Good, {evil} Evil, {} characters, {players} seats. A legal roster needs exactly one demon and Good at least equaling Evil, using {players} different characters.",
        characters.len()
    )
}

fn preview(
    players: usize,
    characters: &[CharacterDraft],
    rows: Option<&[Vec<String>]>,
) -> Result<StaticGame, String> {
    let specs = specs(characters)?;
    match rows {
        None => enumerate_injections(players, specs)
            .map_err(|err| format!("No legal roster yet ({err:?}).")),
        Some(rows) => {
            let rosters = rows
                .iter()
                .map(|row| {
                    Roster(
                        row.iter()
                            .map(|name| {
                                let index = characters
                                    .iter()
                                    .position(|character| character.name == *name)
                                    .expect("row names were checked");
                                CharacterId(index as u16)
                            })
                            .collect(),
                    )
                })
                .collect();
            try_from_rows(specs, rosters)
                .map_err(|err| format!("Those rows are not a legal game ({err:?})."))
        }
    }
}

fn specs(characters: &[CharacterDraft]) -> Result<Vec<CharacterSpec>, String> {
    let names: Vec<String> = characters
        .iter()
        .map(|character| character.name.clone())
        .collect();
    characters
        .iter()
        .enumerate()
        .map(|(index, character)| {
            Ok(CharacterSpec {
                name: character.name.clone(),
                alignment: character.alignment,
                demon: character.demon,
                predicate: character
                    .predicate
                    .formula(CharacterId(index as u16), &names)?,
            })
        })
        .collect()
}

fn roster_catalog(game: &StaticGame) -> String {
    let mut text = String::from("Rosters:\n");
    let shown = game.rosters.len().min(24);
    for index in 0..shown {
        let names: Vec<&str> = game.rosters[index]
            .0
            .iter()
            .map(|id| game.characters[id.0 as usize].name.as_str())
            .collect();
        text.push_str(&format!("  {index}: {}\n", names.join(", ")));
    }
    if shown < game.rosters.len() {
        text.push_str(&format!(
            "  … and {} more. Ids still run from 0 to {}.\n",
            game.rosters.len() - shown,
            game.rosters.len() - 1
        ));
    }
    text
}

#[allow(clippy::too_many_arguments)]
fn document(
    seed: u32,
    stage_cap: u32,
    players: usize,
    enumerated: bool,
    rows: Option<&[Vec<String>]>,
    characters: &[CharacterDraft],
    roster: RosterChoice,
    plans: &Plans,
) -> Value {
    let mut file = Map::new();
    file.insert("seed".into(), json_u32(seed));
    file.insert("stage_cap".into(), json_u32(stage_cap));
    file.insert("players".into(), json_usize(players));
    file.insert(
        "urs".into(),
        Value::String(if enumerated { "enumerated" } else { "rows" }.into()),
    );
    file.insert(
        "roster".into(),
        match roster {
            RosterChoice::Random => Value::String("random".into()),
            RosterChoice::Fixed(index) => json_usize(index),
        },
    );
    file.insert(
        "characters".into(),
        Value::Array(characters.iter().map(CharacterDraft::to_json).collect()),
    );
    if let Some(rows) = rows {
        file.insert(
            "rows".into(),
            Value::Array(
                rows.iter()
                    .map(|row| Value::Array(row.iter().cloned().map(Value::String).collect()))
                    .collect(),
            ),
        );
    }
    let seats: Vec<Value> = plans.plans.iter().map(Plan::to_json).collect();
    if plans.by_role {
        let mut roles = Map::new();
        roles.insert("demon".into(), seats[0].clone());
        roles.insert("evil".into(), seats[1].clone());
        roles.insert("good".into(), seats[2].clone());
        file.insert("seats_by_role".into(), Value::Object(roles));
    } else {
        file.insert("seats".into(), Value::Array(seats));
    }
    Value::Object(file)
}

fn json_u32(value: u32) -> Value {
    Value::Number(value.into())
}

fn json_usize(value: usize) -> Value {
    Value::Number((value as u64).into())
}

fn json_i32(value: i32) -> Value {
    Value::Number(value.into())
}

impl CharacterDraft {
    fn to_json(&self) -> Value {
        let mut character = Map::new();
        character.insert("name".into(), Value::String(self.name.clone()));
        character.insert(
            "alignment".into(),
            Value::String(
                match self.alignment {
                    Alignment::Good => "good",
                    Alignment::Evil => "evil",
                }
                .into(),
            ),
        );
        character.insert("demon".into(), Value::Bool(self.demon));
        character.insert("predicate".into(), self.predicate.to_json());
        Value::Object(character)
    }
}

impl Plan {
    fn to_json(&self) -> Value {
        let mut seat = Map::new();
        seat.insert("play".into(), self.play.to_json());
        if !matches!(self.play, PlayKind::Human) {
            if self.watch {
                seat.insert("watch".into(), Value::Bool(true));
            }
            if self.step {
                seat.insert("step".into(), Value::Bool(true));
            }
        }
        if self.attributes_silent {
            seat.insert("attributes".into(), Value::String("level0-silent".into()));
        }
        Value::Object(seat)
    }
}

impl PlayKind {
    fn to_json(&self) -> Value {
        match self {
            PlayKind::Human => Value::String("human".into()),
            PlayKind::Level0Speak => Value::String("level0".into()),
            PlayKind::Level0Silent => {
                let mut level0 = Map::new();
                level0.insert("level0".into(), Value::String("silent".into()));
                Value::Object(level0)
            }
            PlayKind::Level(depth) => {
                let mut level = Map::new();
                level.insert("level".into(), json_u32(*depth));
                Value::Object(level)
            }
            PlayKind::Cover => Value::String("cover".into()),
            PlayKind::Reply => Value::String("reply".into()),
            PlayKind::DemonSupport => Value::String("demon-support".into()),
            PlayKind::Respond => Value::String("respond".into()),
            PlayKind::Focal => Value::String("focal".into()),
            PlayKind::Diagnose => Value::String("diagnose".into()),
            PlayKind::Mirror => Value::String("mirror".into()),
            PlayKind::Margin => Value::String("margin".into()),
            PlayKind::Stub => Value::String("stub".into()),
        }
    }
}

impl Pred {
    fn names(&self, out: &mut Vec<String>) {
        match self {
            Pred::Seat(_, name) | Pred::InPlay(name) => out.push(name.clone()),
            Pred::Not(inner) => inner.names(out),
            Pred::And(parts) | Pred::Or(parts) => {
                for part in parts {
                    part.names(out);
                }
            }
            _ => {}
        }
    }

    fn to_json(&self) -> Value {
        match self {
            Pred::True => Value::Bool(true),
            Pred::False => Value::Bool(false),
            Pred::Demon(offset) => {
                let mut demon = Map::new();
                demon.insert("demon".into(), json_i32(*offset));
                Value::Object(demon)
            }
            Pred::Align(offset, alignment) => {
                let mut align = Map::new();
                align.insert(
                    "align".into(),
                    Value::Array(vec![
                        json_i32(*offset),
                        Value::String(
                            match alignment {
                                Alignment::Good => "good",
                                Alignment::Evil => "evil",
                            }
                            .into(),
                        ),
                    ]),
                );
                Value::Object(align)
            }
            Pred::Seat(offset, name) => {
                let mut seat = Map::new();
                seat.insert(
                    "seat".into(),
                    Value::Array(vec![json_i32(*offset), Value::String(name.clone())]),
                );
                Value::Object(seat)
            }
            Pred::InPlay(name) => {
                let mut in_play = Map::new();
                in_play.insert("in_play".into(), Value::String(name.clone()));
                Value::Object(in_play)
            }
            Pred::Parity { of, even } => {
                let mut parity = Map::new();
                let key = if *even { "even" } else { "odd" };
                parity.insert(key.into(), Value::String((*of).into()));
                Value::Object(parity)
            }
            Pred::Not(inner) => {
                let mut not = Map::new();
                not.insert("not".into(), inner.to_json());
                Value::Object(not)
            }
            Pred::And(parts) => {
                let mut and = Map::new();
                and.insert(
                    "and".into(),
                    Value::Array(parts.iter().map(Pred::to_json).collect()),
                );
                Value::Object(and)
            }
            Pred::Or(parts) => {
                let mut or = Map::new();
                or.insert(
                    "or".into(),
                    Value::Array(parts.iter().map(Pred::to_json).collect()),
                );
                Value::Object(or)
            }
        }
    }

    fn formula(&self, owner: CharacterId, names: &[String]) -> Result<PredicateFormula, String> {
        Ok(match self {
            Pred::True => PredicateFormula::True,
            Pred::False => PredicateFormula::False,
            Pred::Demon(offset) => PredicateFormula::RelativeDemon {
                owner,
                offset: *offset,
            },
            Pred::Align(offset, alignment) => PredicateFormula::RelativeAlign {
                owner,
                offset: *offset,
                alignment: *alignment,
            },
            Pred::Seat(offset, name) => PredicateFormula::RelativeIs {
                owner,
                offset: *offset,
                character: character_index(name, names)?,
            },
            Pred::InPlay(name) => PredicateFormula::InPlay(character_index(name, names)?),
            Pred::Parity { of, even } => PredicateFormula::Parity {
                of: match *of {
                    "good" => sim::ParityOf::Good,
                    "demon" => sim::ParityOf::DemonSeat,
                    _ => sim::ParityOf::Evil,
                },
                even: *even,
            },
            Pred::Not(inner) => PredicateFormula::Not(Box::new(inner.formula(owner, names)?)),
            Pred::And(parts) => PredicateFormula::And(parts_formula(parts, owner, names)?),
            Pred::Or(parts) => PredicateFormula::Or(parts_formula(parts, owner, names)?),
        })
    }
}

fn character_index(name: &str, names: &[String]) -> Result<CharacterId, String> {
    names
        .iter()
        .position(|found| found == name)
        .map(|index| CharacterId(index as u16))
        .ok_or_else(|| format!("unknown character {name}"))
}

fn parts_formula(
    parts: &[Pred],
    owner: CharacterId,
    names: &[String],
) -> Result<Vec<PredicateFormula>, String> {
    parts
        .iter()
        .map(|part| part.formula(owner, names))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::PathBuf;

    use super::conduct;
    use crate::load;

    #[test]
    fn a_scripted_interview_writes_a_loadable_game() {
        let answers = "\
3
1
D
2
y
1
X
1
1
Y
1
3
1
n
1
1
1
4
1
5
y
y
y
n
1
y
1
32
";
        let path = temp_path("wizard-game.json");
        let library = temp_path("wizard-characters.json");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&library);
        let mut output = Vec::new();
        conduct(&mut Cursor::new(answers), &mut output, &path, &library)
            .unwrap_or_else(|err| panic!("{err}\n---\n{}", String::from_utf8_lossy(&output)));
        let text = std::fs::read_to_string(&path).expect("written");
        let loaded = load(&text).unwrap_or_else(|err| panic!("{err}\n{text}"));
        assert_eq!(loaded.game.rosters.len(), 6);
        assert_eq!(loaded.predicate_text[2], "the next player is the demon");
        let saved = std::fs::read_to_string(&library).expect("character list");
        assert!(saved.contains("\"D\""), "{saved}");
        let _ = std::fs::remove_file(&library);
        let crate::Assignment::Seats(seats) = &loaded.assignment else {
            panic!("the script chose seats");
        };
        assert_eq!(seats[0].label, "human");
        assert_eq!(seats[1].label, "Level 1");
        assert!(seats[1].watch && seats[1].step);
        assert_eq!(seats[2].label, "Cover");
        assert!(seats[2].watch && !seats[2].step);
        let shown = String::from_utf8(output).expect("utf8");
        assert!(shown.contains("? for more"), "{shown}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn question_mark_explains_and_quit_writes_nothing() {
        let path = temp_path("wizard-quit.json");
        let library = temp_path("wizard-quit-characters.json");
        let _ = std::fs::remove_file(&path);
        let mut output = Vec::new();
        let err = conduct(&mut Cursor::new("?\nquit\n"), &mut output, &path, &library).unwrap_err();
        assert!(err.contains("Nothing was written"), "{err}");
        assert!(!path.exists());
        let shown = String::from_utf8(output).expect("utf8");
        assert!(shown.contains("at least 3"), "{shown}");
    }

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ))
    }
}

//! Sockets, prompts, and the [`StageDriver`] that seats humans and bots.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::{fs, io, thread};

use sim::Draw;
use sim::{
    compile, is_banned, play_driven, Alignment, BitSet, Cover, DemonSupport, Diagnose, DrivenError,
    DrivenSeat, DriverError, Bayes, Focal, Level0, LevelK, Margin, Mirror, MurderCtx, PlayerId,
    PlayerMask, Policy, QueryCtx, Reply, Respond, RosterId, Run, SeatTurn, SetPool, StageDriver,
    Statement, StaticGame, StubPolicy, TalkAction, VoteGuess,
};

use crate::claim::{explain, parse_claim, seat_label, Parsed};
use crate::config::{load, resolve_seats, Controller, Loaded, SeatPlan};
use crate::draw::SeededDraw;

/// Copy this terminal onto a seat socket.
///
/// Lines typed here are the seat's commands. Text from the driver is printed here.
pub fn attach(path: &Path) -> Result<(), String> {
    let stream = UnixStream::connect(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let mut inbound = stream.try_clone().map_err(|err| format!("attach: {err}"))?;
    let mut outbound = stream;
    thread::spawn(move || {
        let mut stdin = io::stdin();
        let _ = io::copy(&mut stdin, &mut outbound);
        let _ = outbound.shutdown(Shutdown::Write);
    });
    let mut stdout = io::stdout();
    let _ = io::copy(&mut inbound, &mut stdout);
    Ok(())
}

/// Load `text`, wait for the watched seats, and play one game.
///
/// Sockets are `seat-<n>.sock` inside `session_dir`.
pub fn run_session(text: &str, session_dir: &Path, trace: bool) -> Result<(), String> {
    let loaded = load(text)?;
    let mut draw = SeededDraw::new(loaded.seed);
    let roster = match loaded.roster {
        crate::config::RosterPick::Fixed(index) => index,
        crate::config::RosterPick::Random => draw.uniform(loaded.game.rosters.len()),
    };
    draw.queue_first(roster);
    let plans = resolve_seats(&loaded, roster)?;
    let tables = policy_tables(&plans);
    let driven = driven_seats(&tables);
    let mut session = Session::open(&loaded, plans, roster, session_dir, trace)?;
    match play_driven(
        &loaded.game,
        &mut SetPool::new(),
        &driven,
        &mut session,
        &mut draw,
        loaded.stage_cap,
    ) {
        Ok(_) => Ok(()),
        Err(DrivenError::Driver(DriverError::Closed { player })) => {
            Err(format!("{} closed. The session stops.", seat_label(player)))
        }
        Err(DrivenError::Play(error)) => Err(format!("play: {error:?}")),
    }
}

struct Tables {
    attributed: Vec<Bot>,
    tail: Vec<Bot>,
    true_level: Vec<u32>,
}

fn policy_tables(plans: &[SeatPlan]) -> Tables {
    let mut attributed = Vec::new();
    let mut tail = Vec::new();
    let mut true_level = Vec::new();
    for plan in plans {
        attributed.push(Bot::Level0(plan.attributed));
        tail.push(match plan.controller {
            Controller::Human => Bot::Stub(StubPolicy),
            other => Bot::from_controller(other),
        });
        true_level.push(plan.true_level);
    }
    Tables {
        attributed,
        tail,
        true_level,
    }
}

fn driven_seats(tables: &Tables) -> Vec<DrivenSeat<'_>> {
    tables
        .attributed
        .iter()
        .zip(tables.tail.iter())
        .enumerate()
        .map(|(index, (attributed, tail))| DrivenSeat {
            attributed_policy: attributed,
            tail_policy: tail,
            true_level: tables.true_level[index],
            attributes: 0,
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Bot {
    Level0(Level0),
    LevelK(LevelK),
    Focal(Focal),
    Cover(Cover),
    Reply(Reply),
    DemonSupport(DemonSupport),
    Respond(Respond),
    Stub(StubPolicy),
    Diagnose(Diagnose),
    Mirror(Mirror),
    Margin(Margin),
    Bayes(Bayes),
}

impl Bot {
    fn from_controller(controller: Controller) -> Self {
        match controller {
            Controller::Human => Bot::Stub(StubPolicy),
            Controller::Level0(policy) => Bot::Level0(policy),
            Controller::LevelK(level, base) => Bot::LevelK(LevelK::over(level, base)),
            Controller::Focal => Bot::Focal(Focal),
            Controller::Cover => Bot::Cover(Cover),
            Controller::Reply => Bot::Reply(Reply),
            Controller::DemonSupport => Bot::DemonSupport(DemonSupport),
            Controller::Respond => Bot::Respond(Respond {
                guess: VoteGuess::Singleton,
            }),
            Controller::Stub => Bot::Stub(StubPolicy),
            Controller::Diagnose => Bot::Diagnose(Diagnose),
            Controller::Mirror => Bot::Mirror(Mirror),
            Controller::Margin => Bot::Margin(Margin),
            Controller::Bayes => Bot::Bayes(Bayes),
        }
    }
}

impl Policy for Bot {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        match self {
            Bot::Level0(policy) => policy.talk(ctx, pool),
            Bot::LevelK(policy) => policy.talk(ctx, pool),
            Bot::Focal(policy) => policy.talk(ctx, pool),
            Bot::Cover(policy) => policy.talk(ctx, pool),
            Bot::Reply(policy) => policy.talk(ctx, pool),
            Bot::DemonSupport(policy) => policy.talk(ctx, pool),
            Bot::Respond(policy) => policy.talk(ctx, pool),
            Bot::Stub(policy) => policy.talk(ctx, pool),
            Bot::Diagnose(policy) => policy.talk(ctx, pool),
            Bot::Mirror(policy) => policy.talk(ctx, pool),
            Bot::Margin(policy) => policy.talk(ctx, pool),
            Bot::Bayes(policy) => policy.talk(ctx, pool),
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        match self {
            Bot::Level0(policy) => policy.vote(ctx),
            Bot::LevelK(policy) => policy.vote(ctx),
            Bot::Focal(policy) => policy.vote(ctx),
            Bot::Cover(policy) => policy.vote(ctx),
            Bot::Reply(policy) => policy.vote(ctx),
            Bot::DemonSupport(policy) => policy.vote(ctx),
            Bot::Respond(policy) => policy.vote(ctx),
            Bot::Stub(policy) => policy.vote(ctx),
            Bot::Diagnose(policy) => policy.vote(ctx),
            Bot::Mirror(policy) => policy.vote(ctx),
            Bot::Margin(policy) => policy.vote(ctx),
            Bot::Bayes(policy) => policy.vote(ctx),
        }
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        match self {
            Bot::Level0(policy) => policy.murder(ctx),
            Bot::LevelK(policy) => policy.murder(ctx),
            Bot::Focal(policy) => policy.murder(ctx),
            Bot::Cover(policy) => policy.murder(ctx),
            Bot::Reply(policy) => policy.murder(ctx),
            Bot::DemonSupport(policy) => policy.murder(ctx),
            Bot::Respond(policy) => policy.murder(ctx),
            Bot::Stub(policy) => policy.murder(ctx),
            Bot::Diagnose(policy) => policy.murder(ctx),
            Bot::Mirror(policy) => policy.murder(ctx),
            Bot::Margin(policy) => policy.murder(ctx),
            Bot::Bayes(policy) => policy.murder(ctx),
        }
    }
}

struct Runtime {
    bot: Option<Bot>,
    committed: bool,
    watch: bool,
    step: bool,
    label: String,
}

struct Session {
    game: StaticGame,
    predicate_text: Vec<String>,
    names: Vec<String>,
    trace: bool,
    roster: usize,
    seats: Vec<Runtime>,
    hub: Hub,
    ballots: Vec<PlayerMask>,
    printed_prefix: usize,
    printed_silence: u32,
    setup_shown: Vec<bool>,
}

impl Session {
    fn open(
        loaded: &Loaded,
        plans: Vec<SeatPlan>,
        roster: usize,
        session_dir: &Path,
        trace: bool,
    ) -> Result<Self, String> {
        let names = loaded
            .game
            .characters
            .iter()
            .map(|character| character.name.clone())
            .collect();
        let predicate_text = loaded.predicate_text.clone();
        let game = loaded.game.clone();
        let mut seats = Vec::new();
        for plan in plans {
            let bot = match plan.controller {
                Controller::Human => None,
                other => Some(Bot::from_controller(other)),
            };
            seats.push(Runtime {
                bot,
                committed: false,
                watch: plan.watch,
                step: plan.step,
                label: plan.label,
            });
        }
        let hub = Hub::bind(session_dir, &seats)?;
        let players = seats.len();
        Ok(Self {
            game,
            predicate_text,
            names,
            trace,
            roster,
            seats,
            hub,
            ballots: vec![PlayerMask(0); players],
            printed_prefix: 0,
            printed_silence: 0,
            setup_shown: vec![false; players],
        })
    }

    fn players(&self) -> usize {
        self.seats.len()
    }

    fn write(&mut self, seat: usize, text: &str) -> Result<(), DriverError> {
        let Some(pipe) = self.hub.pipes[seat].as_mut() else {
            return Ok(());
        };
        pipe.write
            .write_all(text.as_bytes())
            .and_then(|_| pipe.write.flush())
            .map_err(|_| DriverError::Closed {
                player: PlayerId(seat as u16),
            })
    }

    fn write_watched(&mut self, text: &str) -> Result<(), DriverError> {
        for seat in 0..self.players() {
            if self.seats[seat].watch {
                self.write(seat, text)?;
            }
        }
        Ok(())
    }

    fn announce(&mut self, turns: &[SeatTurn<'_>], sets: &[BitSet]) -> Result<(), DriverError> {
        for (seat, turn) in turns.iter().enumerate() {
            if self.seats[seat].watch && !self.setup_shown[seat] {
                self.write(seat, &self.setup_text(turn))?;
                self.setup_shown[seat] = true;
            }
        }
        let view = turns[0].query.view;
        if view.silent_run < self.printed_silence {
            self.printed_silence = view.silent_run;
        }
        for statement in view.prefix.0.iter().skip(self.printed_prefix) {
            if matches!(statement, Statement::Said { .. }) {
                let line = self.render(statement, turns, sets);
                self.write_watched(&line)?;
            }
        }
        self.printed_prefix = view.prefix.0.len();
        Ok(())
    }

    fn note_silence(&mut self, already: u32) -> Result<(), DriverError> {
        self.write_watched("Silence.\n")?;
        self.printed_silence = already + 1;
        Ok(())
    }

    fn setup_text(&self, turn: &SeatTurn<'_>) -> String {
        let me = turn.query.me;
        let obs = &turn.query.cells.cell_obs[me.0 as usize][turn.query.cell.0 as usize];
        let character = &self.game.characters[obs.character.0 as usize];
        let alignment = alignment_name(character.alignment);
        let predicate = if obs.predicate_holds {
            "predicate holds"
        } else {
            "predicate does not hold"
        };
        let demon = match obs.demon_player {
            Some(player) => format!("demon is {}", seat_label(player)),
            None => "demon is none".to_string(),
        };
        let mut listed = String::from("Characters: ");
        for (index, character) in self.game.characters.iter().enumerate() {
            if index > 0 {
                listed.push_str(", ");
            }
            let mark = if character.demon { ", demon" } else { "" };
            listed.push_str(&format!(
                "{} ({}{mark}, predicate: {})",
                character.name,
                alignment_name(character.alignment),
                self.predicate_text[index]
            ));
        }
        format!(
            "You are {}.\n{}, {alignment}, {predicate}, {demon}.\n\n{listed}.\nRosters: {}.\n",
            seat_label(me),
            character.name,
            self.game.rosters.len()
        )
    }

    fn render(&self, statement: &Statement, turns: &[SeatTurn<'_>], sets: &[BitSet]) -> String {
        match statement {
            Statement::Silence => "Silence.\n".to_string(),
            Statement::Said { player, message } => {
                let text = match sets.get(message.0 as usize) {
                    Some(bits) => explain(bits, &turns[player.0 as usize].query),
                    None => format!("set {}", message.0),
                };
                format!("{} said {text}.\n", seat_label(*player))
            }
        }
    }

    fn private_lines(
        &mut self,
        seat: usize,
        turn: &SeatTurn<'_>,
        sets: &[BitSet],
    ) -> Result<(), DriverError> {
        for action in turn.own_talk {
            let TalkAction::Say(message) = action else {
                continue;
            };
            if is_banned(&turn.query.view.prefix, turn.query.me, *message) {
                continue;
            }
            let text = match sets.get(message.0 as usize) {
                Some(bits) => explain(bits, &turn.query),
                None => format!("set {}", message.0),
            };
            self.write(seat, &format!("You submitted say {text}, not drawn.\n"))?;
        }
        Ok(())
    }

    fn answer(
        &mut self,
        seat: usize,
        line: &str,
        turns: &[SeatTurn<'_>],
        sets: &[BitSet],
    ) -> Result<bool, DriverError> {
        let line = line.trim();
        if line == "look" {
            self.write(seat, &self.setup_text(&turns[seat]))?;
            return Ok(true);
        }
        if line == "said" {
            self.write(seat, &self.transcript(turns, sets))?;
            self.private_lines(seat, &turns[seat], sets)?;
            return Ok(true);
        }
        if line == "help" {
            self.write(seat, HELP)?;
            return Ok(true);
        }
        if let Some(rest) = line.strip_prefix("roster") {
            let rest = rest.trim();
            let id: usize = match rest.parse() {
                Ok(id) => id,
                Err(_) => {
                    self.write(seat, "roster <id>\n")?;
                    return Ok(true);
                }
            };
            if id >= self.game.rosters.len() {
                self.write(
                    seat,
                    &format!("roster {id} is outside 0..{}\n", self.game.rosters.len()),
                )?;
            } else {
                self.write(seat, &format!("{}\n", self.roster_line(id)))?;
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn transcript(&self, turns: &[SeatTurn<'_>], sets: &[BitSet]) -> String {
        let mut text = String::from("Transcript:\n");
        let prefix = &turns[0].query.view.prefix;
        if prefix.0.is_empty() {
            text.push_str("  (none)\n");
        } else {
            for statement in &prefix.0 {
                text.push_str("  ");
                text.push_str(&self.render(statement, turns, sets));
            }
        }
        text
    }

    fn roster_line(&self, roster: usize) -> String {
        let names: Vec<&str> = self.game.rosters[roster]
            .0
            .iter()
            .map(|id| self.game.characters[id.0 as usize].name.as_str())
            .collect();
        format!("roster {roster}: {}", names.join(", "))
    }

    fn recv(
        &mut self,
        waiting: &[usize],
        turns: &[SeatTurn<'_>],
        sets: &[BitSet],
        prompt: Prompt,
    ) -> Result<(usize, String), DriverError> {
        loop {
            let (seat, msg) = self.hub.pull(waiting)?;
            match msg {
                Msg::Eof => {
                    return Err(DriverError::Closed {
                        player: PlayerId(seat as u16),
                    })
                }
                Msg::Line(line) => {
                    if self.answer(seat, &line, turns, sets)? {
                        self.write(seat, self.prompt_line(seat, prompt))?;
                        continue;
                    }
                    return Ok((seat, line));
                }
            }
        }
    }

    fn prompt_line(&self, seat: usize, prompt: Prompt) -> &'static str {
        if self.seats[seat].bot.is_some() {
            "press enter to submit\n"
        } else {
            match prompt {
                Prompt::Talk => "[s]ilence, [d]one, say <claim>\n",
                Prompt::Vote => "Vote seats separated by commas, or empty:\n",
                Prompt::Murder => "Choose one living seat:\n",
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Prompt {
    Talk,
    Vote,
    Murder,
}

fn alignment_name(alignment: Alignment) -> &'static str {
    match alignment {
        Alignment::Good => "Good",
        Alignment::Evil => "Evil",
    }
}

const HELP: &str = "\
s              silence this stage
d              stay silent for the rest of deliberation
say <claim>    submit a claim
look           your character again
said           the public transcript
roster <id>    one roster
help           this list
Vote: seat numbers separated by commas, or an empty line.
Murder: one living seat number.
P1 is seat 0.
";

enum Msg {
    Line(String),
    Eof,
}

struct Pipe {
    write: UnixStream,
    reader: Option<JoinHandle<()>>,
}

struct Hub {
    rx: Receiver<(usize, Msg)>,
    mail: Vec<VecDeque<Msg>>,
    pipes: Vec<Option<Pipe>>,
}

impl Hub {
    fn bind(dir: &Path, seats: &[Runtime]) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
        let (tx, rx) = mpsc::channel();
        let mut pipes = Vec::new();
        for (seat, runtime) in seats.iter().enumerate() {
            if !runtime.watch {
                pipes.push(None);
                continue;
            }
            let path = dir.join(format!("seat-{seat}.sock"));
            let _ = fs::remove_file(&path);
            let listener =
                UnixListener::bind(&path).map_err(|err| format!("{}: {err}", path.display()))?;
            println!(
                "seat {seat}  {:<14} cargo run -p play -- attach {}",
                runtime.label,
                path.display()
            );
            println!("waiting for seat {seat} ({})", runtime.label);
            let (stream, _) = listener
                .accept()
                .map_err(|err| format!("{}: {err}", path.display()))?;
            let read = stream
                .try_clone()
                .map_err(|err| format!("seat {seat}: {err}"))?;
            let tx = tx.clone();
            let reader = thread::spawn(move || read_socket(seat, read, tx));
            pipes.push(Some(Pipe {
                write: stream,
                reader: Some(reader),
            }));
        }
        drop(tx);
        Ok(Self {
            rx,
            mail: (0..seats.len()).map(|_| VecDeque::new()).collect(),
            pipes,
        })
    }

    fn pull(&mut self, waiting: &[usize]) -> Result<(usize, Msg), DriverError> {
        for seat in waiting {
            if let Some(msg) = self.mail[*seat].pop_front() {
                return Ok((*seat, msg));
            }
        }
        loop {
            let (seat, msg) = self.rx.recv().map_err(|_| DriverError::Closed {
                player: PlayerId(waiting.first().copied().unwrap_or(0) as u16),
            })?;
            if waiting.contains(&seat) {
                return Ok((seat, msg));
            }
            self.mail[seat].push_back(msg);
        }
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        for pipe in self.pipes.iter_mut().flatten() {
            let _ = pipe.write.shutdown(Shutdown::Both);
        }
        for pipe in self.pipes.iter_mut().flatten() {
            if let Some(reader) = pipe.reader.take() {
                let _ = reader.join();
            }
        }
    }
}

fn read_socket(seat: usize, stream: UnixStream, tx: Sender<(usize, Msg)>) {
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => {
                let _ = tx.send((seat, Msg::Eof));
                break;
            }
            Ok(_) => {
                if tx.send((seat, Msg::Line(line))).is_err() {
                    break;
                }
            }
        }
    }
}

impl Session {
    fn talk_prompt() -> &'static str {
        "[s]ilence, [d]one, say <claim>\n"
    }

    fn choice_text(action: TalkAction, turn: &SeatTurn<'_>, sets: &[BitSet]) -> String {
        match action {
            TalkAction::Silence => "silence".to_string(),
            TalkAction::Say(message) => match sets.get(message.0 as usize) {
                Some(bits) => format!("say {}", explain(bits, &turn.query)),
                None => format!("say set {}", message.0),
            },
        }
    }

    fn take_say(
        &mut self,
        seat: usize,
        body: &str,
        turn: &SeatTurn<'_>,
        pool: &mut SetPool,
    ) -> Result<Option<TalkAction>, DriverError> {
        let parsed = match parse_claim(
            body.trim(),
            &self.names,
            self.players(),
            self.game.rosters.len(),
        ) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.write(seat, &format!("{err}\n"))?;
                self.write(seat, Self::talk_prompt())?;
                return Ok(None);
            }
        };
        let id = match parsed {
            Parsed::Claim(claim) => compile(&claim, &turn.query, pool),
            Parsed::Rosters(ids) => {
                let set = BitSet::from_ids(self.game.rosters.len(), ids.into_iter().map(RosterId));
                pool.intern(set)
            }
        };
        if is_banned(&turn.query.view.prefix, turn.query.me, id) {
            self.write(seat, "that set is already broadcast\n")?;
            self.write(seat, Self::talk_prompt())?;
            return Ok(None);
        }
        Ok(Some(TalkAction::Say(id)))
    }

    fn human_talk(
        &mut self,
        seat: usize,
        line: &str,
        turn: &SeatTurn<'_>,
        pool: &mut SetPool,
    ) -> Result<Option<TalkAction>, DriverError> {
        let line = line.trim();
        if line == "s" {
            return Ok(Some(TalkAction::Silence));
        }
        if line == "d" {
            self.seats[seat].committed = true;
            return Ok(Some(TalkAction::Silence));
        }
        if let Some(body) = line.strip_prefix("say ") {
            return self.take_say(seat, body, turn, pool);
        }
        if line == "say" {
            self.write(seat, "enter s, d, or say <claim>\n")?;
            self.write(seat, Self::talk_prompt())?;
            return Ok(None);
        }
        self.write(seat, "enter s, d, or say <claim>\n")?;
        self.write(seat, Self::talk_prompt())?;
        Ok(None)
    }

    fn parse_vote(&self, line: &str) -> Option<PlayerMask> {
        let line = line.trim();
        if line.is_empty() {
            return Some(PlayerMask(0));
        }
        let mut mask = PlayerMask(0);
        for part in line.split(',') {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            let id: u16 = part.parse().ok()?;
            if id as usize >= self.players() || id >= 64 {
                return None;
            }
            mask.insert(PlayerId(id));
        }
        Some(mask)
    }

    fn mask_text(mask: PlayerMask) -> String {
        if mask.0 == 0 {
            return "nobody".to_string();
        }
        let mut labels = Vec::new();
        let mut bits = mask.0;
        let mut id = 0u16;
        while bits != 0 && id < 64 {
            if bits & 1 == 1 {
                labels.push(seat_label(PlayerId(id)));
            }
            bits >>= 1;
            id += 1;
        }
        labels.join(", ")
    }
}

impl StageDriver for Session {
    fn talk(
        &mut self,
        turns: &[SeatTurn<'_>],
        pool: &mut SetPool,
    ) -> Result<Vec<TalkAction>, DriverError> {
        let sets = pool.sets().to_vec();
        self.announce(turns, &sets)?;
        let mut actions = vec![TalkAction::Silence; turns.len()];
        let mut pending = vec![None; turns.len()];
        let mut waiting = Vec::new();
        for (seat, turn) in turns.iter().enumerate() {
            if let Some(bot) = self.seats[seat].bot {
                if self.seats[seat].watch {
                    self.write(seat, "thinking...\n")?;
                }
                let action = bot.talk(&turn.query, pool);
                let sets = pool.sets().to_vec();
                let text = Self::choice_text(action, turn, &sets);
                if self.trace {
                    println!("{}: {text}", seat_label(PlayerId(seat as u16)));
                }
                if self.seats[seat].watch {
                    self.write(
                        seat,
                        &format!("{} chooses: {text}.\n", self.seats[seat].label),
                    )?;
                }
                if self.seats[seat].step {
                    self.write(seat, "press enter to submit\n")?;
                    pending[seat] = Some(action);
                    waiting.push(seat);
                } else {
                    actions[seat] = action;
                }
            } else if self.seats[seat].committed {
                actions[seat] = TalkAction::Silence;
                if self.trace {
                    println!("{}: silence", seat_label(PlayerId(seat as u16)));
                }
            } else {
                self.private_lines(seat, turn, pool.sets())?;
                self.write(seat, Self::talk_prompt())?;
                waiting.push(seat);
            }
        }
        while !waiting.is_empty() {
            let sets = pool.sets().to_vec();
            let (seat, line) = self.recv(&waiting, turns, &sets, Prompt::Talk)?;
            if self.seats[seat].bot.is_some() {
                if line.trim().is_empty() {
                    actions[seat] = pending[seat].expect("stepped bot has an action");
                    waiting.retain(|other| *other != seat);
                } else {
                    self.write(seat, "press enter to submit\n")?;
                }
            } else if let Some(action) = self.human_talk(seat, &line, &turns[seat], pool)? {
                if self.trace {
                    let sets = pool.sets().to_vec();
                    let text = Self::choice_text(action, &turns[seat], &sets);
                    println!("{}: {text}", seat_label(PlayerId(seat as u16)));
                }
                actions[seat] = action;
                waiting.retain(|other| *other != seat);
            }
        }
        if actions
            .iter()
            .all(|action| matches!(action, TalkAction::Silence))
        {
            let already = turns[0].query.view.silent_run;
            self.note_silence(already)?;
        }
        Ok(actions)
    }

    fn blocks_tail(&self, seat: usize) -> bool {
        self.seats[seat].bot.is_none() && !self.seats[seat].committed
    }

    fn vote(&mut self, turns: &[SeatTurn<'_>]) -> Result<Vec<PlayerMask>, DriverError> {
        let sets = turns[0].query.view.sets.clone();
        let header = self.transcript(turns, &sets);
        let mut ballots = vec![PlayerMask(0); turns.len()];
        let mut pending = vec![None; turns.len()];
        let mut waiting = Vec::new();
        for (seat, turn) in turns.iter().enumerate() {
            if let Some(bot) = self.seats[seat].bot {
                if self.seats[seat].watch {
                    self.write(seat, "thinking...\n")?;
                }
                let mask = bot.vote(&turn.query);
                let text = format!(
                    "{} votes for {}.\n",
                    self.seats[seat].label,
                    Self::mask_text(mask)
                );
                if self.seats[seat].watch {
                    self.write(seat, &text)?;
                }
                if self.seats[seat].step {
                    self.write(seat, "press enter to submit\n")?;
                    pending[seat] = Some(mask);
                    waiting.push(seat);
                } else {
                    ballots[seat] = mask;
                }
            } else {
                self.write(seat, &header)?;
                self.write(seat, "Vote seats separated by commas, or empty:\n")?;
                waiting.push(seat);
            }
        }
        while !waiting.is_empty() {
            let (seat, line) = self.recv(&waiting, turns, &sets, Prompt::Vote)?;
            if self.seats[seat].bot.is_some() {
                if line.trim().is_empty() {
                    ballots[seat] = pending[seat].expect("stepped bot has a ballot");
                    waiting.retain(|other| *other != seat);
                } else {
                    self.write(seat, "press enter to submit\n")?;
                }
            } else if let Some(mask) = self.parse_vote(&line) {
                ballots[seat] = mask;
                waiting.retain(|other| *other != seat);
            } else {
                self.write(
                    seat,
                    &format!(
                        "enter a comma-separated list of seats in 0..{}, or empty\n",
                        self.players()
                    ),
                )?;
                self.write(seat, "Vote seats separated by commas, or empty:\n")?;
            }
        }
        self.ballots = ballots.clone();
        Ok(ballots)
    }

    fn execution(
        &mut self,
        executed: Option<PlayerId>,
        alive: PlayerMask,
    ) -> Result<(), DriverError> {
        let demon = self.game.demon_of[self.roster];
        let who = match executed {
            Some(player) => seat_label(player),
            None => "nobody".to_string(),
        };
        let murder = executed != Some(demon);
        let mut line = format!("Executed: {who}.\n");
        if murder {
            line.push_str("The demon is choosing.\n");
        }
        let _ = alive;
        for seat in 0..self.players() {
            if !self.seats[seat].watch {
                continue;
            }
            if murder && PlayerId(seat as u16) == demon {
                continue;
            }
            self.write(seat, &line)?;
        }
        Ok(())
    }

    fn murder(&mut self, turn: &sim::MurderTurn<'_>) -> Result<PlayerId, DriverError> {
        let seat = turn.query.me.0 as usize;
        let executed = match turn.executed {
            Some(player) => seat_label(player),
            None => "nobody".to_string(),
        };
        if let Some(bot) = self.seats[seat].bot {
            if self.seats[seat].watch {
                self.write(seat, "thinking...\n")?;
            }
            let target = bot.murder(&MurderCtx {
                query: turn.query,
                executed: turn.executed,
                alive: turn.alive,
            });
            if self.seats[seat].watch {
                self.write(
                    seat,
                    &format!(
                        "{} murders {}.\n",
                        self.seats[seat].label,
                        seat_label(target)
                    ),
                )?;
            }
            if self.seats[seat].step {
                self.write(seat, "press enter to submit\n")?;
                let turns = [SeatTurn {
                    query: turn.query,
                    own_talk: &[],
                }];
                loop {
                    let (who, line) = self.recv(&[seat], &turns, &[], Prompt::Murder)?;
                    let _ = who;
                    if line.trim().is_empty() {
                        break;
                    }
                    self.write(seat, "press enter to submit\n")?;
                }
            }
            return Ok(target);
        }
        let ballot = Self::mask_text(self.ballots[seat]);
        self.write(
            seat,
            &format!(
                "Executed: {executed}.\nLiving: {}.\nYour ballot: {ballot}.\nChoose one living seat:\n",
                Self::mask_text(turn.alive)
            ),
        )?;
        let turns = [SeatTurn {
            query: turn.query,
            own_talk: &[],
        }];
        loop {
            let sets = turn.query.view.sets.clone();
            let (_who, line) = self.recv(&[seat], &turns, &sets, Prompt::Murder)?;
            let line = line.trim();
            if let Ok(id) = line.parse::<u16>() {
                let player = PlayerId(id);
                if id < 64 && turn.alive.contains(player) {
                    return Ok(player);
                }
            }
            self.write(seat, "enter one living seat\n")?;
            self.write(seat, "Choose one living seat:\n")?;
        }
    }

    fn finished(&mut self, run: &Run) {
        match run {
            Run::Capped(_) => {
                println!("Play capped before the vote.");
                let _ = self.write_watched("Play capped before the vote.\n");
            }
            Run::Completed(play) => {
                println!("Roster: {}", self.roster_line(play.roster.0 as usize));
                let ballots: Vec<String> = play
                    .votes
                    .iter()
                    .enumerate()
                    .map(|(seat, mask)| {
                        format!(
                            "{}: {}",
                            seat_label(PlayerId(seat as u16)),
                            Self::mask_text(*mask)
                        )
                    })
                    .collect();
                println!("Ballots: {}", ballots.join("; "));
                let executed = match play.executed {
                    Some(player) => seat_label(player),
                    None => "nobody".to_string(),
                };
                println!("Executed: {executed}.");
                let murdered = match play.murdered {
                    Some(player) => seat_label(player),
                    None => "nobody".to_string(),
                };
                println!("Murdered: {murdered}.");
                println!("Score: {}", play.score);
                for (seat, utility) in play.utilities.iter().enumerate() {
                    println!("{} utility: {utility}", seat_label(PlayerId(seat as u16)));
                    let _ = self.write(seat, &format!("Utility: {utility}\n"));
                }
            }
        }
    }
}

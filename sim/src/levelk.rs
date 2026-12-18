//! Level-0 heuristics, level-k search, and the script that locks the phase rules.
//!
//! Tie-break is lowest [`PlayerId`] wherever the action is a seat. Talk ties use
//! the candidate order below: the first maximum wins. A random tie-break is a
//! mixed strategy and is out of this crate.
//!
//! Level `k` attributes level `k - 1`. The bottom of that chain is [`Level0`],
//! not [`LevelK`]` { level: 0 }`. The engine must snapshot with the attributed
//! policy. Snapshotting [`LevelK::talk`] would nest a search inside every cell.

use std::collections::HashSet;

use crate::belief::{credence, update_on_statement, update_on_tail, CellTable};
use crate::bitset::BitSet;
use crate::cells::CellPartition;
use crate::claims::{compile, Claim};
use crate::game::{Alignment, StaticGame};
use crate::ids::PlayerMask;
use crate::ids::{CellId, CharacterId, PlayerId, RosterId, SetId};
use crate::policy::{MurderCtx, Policy, QueryCtx};
use crate::pool::SetPool;
use crate::score::{execution_result, terminal_score, utilities};
use crate::tail::{occupied_cells_stay_silent, TailCheck};
use crate::transcript::{is_banned, Statement, TalkAction, WorkingView};

/// Level 0. Reads only the queried row and the public columns.
///
/// Both variants share the vote and murder rules. The talk rule is the variant.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Level0 {
    /// Always [`TalkAction::Silence`].
    Silent,
    /// Intern and say the member set of the queried cell, once.
    ///
    /// The cell is [`QueryCtx::cell`] of [`QueryCtx::me`], including when that
    /// row is counterfactual. If that set is already banned for `me`, stay silent.
    BroadcastCell,
    /// Good cells play [`Level0::BroadcastCell`]. Evil cells lie.
    ///
    /// An Evil cell says, once, that its own seat holds a Good character. The
    /// character is the Good character at index `seat % good_count`, scanning
    /// forward past any claim no roster satisfies, and the predicate bit is
    /// claimed true before false. The cell is never consulted, so the claim is
    /// not tuned to anything the seat knows besides its own seat number. An Evil
    /// ballot approves the seat with the highest credence of being Good, never
    /// itself and never the demon. Murder is [`good_argmax_murder`].
    Deceive,
}

/// Level-k search for `level >= 1`.
///
/// Attributes a policy of level `level - 1`, which is [`Level0::BroadcastCell`]
/// when `level == 1` for talk only in the sense that the *bottom* of attribution
/// is the level-0 family the caller is modeling. This type does not pick the
/// level-0 talk variant. The engine passes the attributed [`Policy`] into the
/// belief updates. [`LevelK::talk`] builds hypotheticals by calling that lower
/// policy, not by calling itself at the same level.
///
/// Panics if `level == 0`. Callers use [`Level0`] there.
///
/// # Talk candidates
///
/// The search set is this list plus silence, minus banned ids. It is not the
/// power set. Nested `K`/`C` stacks are not enumerated. They remain available on
/// [`crate::Epistemic`].
///
/// Atoms, which the later clauses refer back to, in this order:
///
/// 1. `SeatIs(player, character)` for ascending players, and for each player
///    ascending characters.
/// 2. `SeatAlign(player, Good)` then `SeatAlign(player, Evil)`, ascending players.
/// 3. `SeatIsDemon(player)`, ascending players.
/// 4. `PredicateHolds(character)`, ascending characters.
/// 5. `OwnCell`.
///
/// Candidates, first maximum wins:
///
/// 1. Silence.
/// 2. Each atom, in the atom order.
/// 3. `Not` of each atom, in the atom order.
/// 4. `And` of two atoms-or-negations. Pairs are lexicographic by atom index, the
///    earlier index first, with no swapped duplicate. Negations are ordered after
///    the bare atoms they negate, bare atom before its negation.
/// 5. `Or` of two atoms-or-negations, same pairing, after every `And`.
/// 6. `Knows(player, atom)` for ascending players, each atom in atom order.
/// 7. `Certain(player, atom)`, same scheme, after every `Knows`.
///
/// Drop a `Say` whose compiled id is banned for the acting player. Two claims
/// that compile to the same id are one candidate. Keep the earliest.
///
/// # Expected utility
///
/// Hold the acting player's candidate fixed. At each roster `k` with positive
/// weight in the acting cell, other seats play the snapshotted action of their
/// cell under the attributed policy. The next statement is silence with
/// probability 1 when nobody speaks, and otherwise uniform over the speakers.
/// Each possible next statement produces a table. Score it by the terminal payoff
/// on the hypothesized rows: ballots from each seat after the hypothesized tail
/// update, the execution those ballots produce, and, when that row's demon is
/// still alive, the murder read from the demon's row among players alive after
/// that hypothesized execution. The payoff uses `align_of[k]` and that
/// hypothesis's living set. Average over `k` by the acting cell's weights.
///
/// The hypothetical uses [`crate::occupied_cells_stay_silent`] under the
/// attributed policies. [`QueryCtx`] carries no stage cap, so the cap is one
/// stage past the stages already visible on the view. That is enough for an
/// attributed [`Level0`], which ignores silent-run length. [`TailCheck::Cap`]
/// panics instead of scoring a game whose tail was not proved.
///
/// Vote candidates are every mask with bits only in `0..N`, including empty.
/// On a tie, the smallest mask as a `u64` wins. Murder candidates are every
/// player in the post-execution living set, including the demon. On a tie, the
/// lowest [`PlayerId`] wins. Suicide is legal for this search. It is not
/// [`Level0`]'s murder rule.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct LevelK {
    /// Search depth. Must be at least 1.
    pub level: u32,
    /// The level-0 policy at the bottom of the attribution chain. Level 1
    /// attributes it directly, and deeper levels bottom out in it.
    pub base: Level0,
}

impl LevelK {
    /// Level `level` over truthful level-0 ([`Level0::BroadcastCell`]).
    pub fn new(level: u32) -> Self {
        Self::over(level, Level0::BroadcastCell)
    }

    /// Level `level` over the given level-0 policy.
    pub fn over(level: u32, base: Level0) -> Self {
        Self { level, base }
    }
}

/// Submit one set until it is published, then stay silent.
///
/// Ignores the table. After the broadcast, saying the set again is illegal, so
/// the script goes silent instead. "Always name a fixed set" is not a legal
/// policy past that broadcast.
///
/// Vote is the empty mask. Murder is the lowest [`PlayerId`] in
/// [`crate::MurderCtx::alive`]. Both are legal pure actions. The script exists
/// to lock deliberation, not to choose a lynch.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct SubmitUntilPublished {
    /// Set to resubmit until this player broadcasts it.
    pub message: SetId,
}

impl Policy for Level0 {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        match self {
            Level0::Silent => TalkAction::Silence,
            Level0::BroadcastCell => broadcast_cell(ctx, pool),
            Level0::Deceive => deceive_talk(ctx, pool),
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        match self {
            Level0::Deceive if is_evil(ctx) => evil_vote(ctx),
            _ => demon_argmax_vote(ctx),
        }
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        good_argmax_murder(ctx)
    }
}

pub(crate) fn broadcast_cell(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    let members = ctx.cells.members[ctx.me.0 as usize][ctx.cell.0 as usize].clone();
    let id = pool.intern(members);
    if is_banned(&ctx.view.prefix, ctx.me, id) {
        TalkAction::Silence
    } else {
        TalkAction::Say(id)
    }
}

fn is_evil(ctx: &QueryCtx) -> bool {
    let obs = ctx.cells.cell_obs[ctx.me.0 as usize][ctx.cell.0 as usize];
    ctx.game.characters[obs.character.0 as usize].alignment == Alignment::Evil
}

/// Talk of [`Level0::Deceive`].
pub(crate) fn deceive_talk(ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
    if !is_evil(ctx) {
        return broadcast_cell(ctx, pool);
    }
    let game = ctx.game;
    let goods: Vec<usize> = (0..game.characters.len())
        .filter(|c| game.characters[*c].alignment == Alignment::Good)
        .collect();
    let me = ctx.me.0 as usize;
    for step in 0..goods.len() {
        let character = goods[(me + step) % goods.len()];
        let predicate = &game.characters[character].predicate;
        for bit in [true, false] {
            let claim = rosters_where(game, |roster| {
                game.char_of[roster][me].0 as usize == character
                    && predicate.contains(RosterId(roster as u32)) == bit
            });
            if claim.count() == 0 {
                continue;
            }
            let id = pool.intern(claim);
            return if is_banned(&ctx.view.prefix, ctx.me, id) {
                TalkAction::Silence
            } else {
                TalkAction::Say(id)
            };
        }
    }
    TalkAction::Silence
}

/// Vote of an Evil [`Level0::Deceive`] cell: the likeliest Good seat that is not
/// this seat and not the demon, or nobody.
pub(crate) fn evil_vote(ctx: &QueryCtx) -> PlayerMask {
    let obs = ctx.cells.cell_obs[ctx.me.0 as usize][ctx.cell.0 as usize];
    let mut best: Option<(OrderedF64, usize)> = None;
    for seat in 0..player_count(ctx.game) {
        let player = PlayerId(seat as u16);
        if player == ctx.me || Some(player) == obs.demon_player {
            continue;
        }
        let score = good_credence(ctx, player);
        match best {
            Some((best_score, _)) if score <= best_score => {}
            _ => best = Some((score, seat)),
        }
    }
    let mut mask = PlayerMask(0);
    if let Some((_, seat)) = best {
        mask.insert(PlayerId(seat as u16));
    }
    mask
}

pub(crate) fn demon_argmax_vote(ctx: &QueryCtx) -> PlayerMask {
    let n = player_count(ctx.game);
    let mut best: Option<(OrderedF64, usize)> = None;
    for seat in 0..n {
        let score = demon_credence(ctx, PlayerId(seat as u16));
        match best {
            Some((best_score, _)) if score > best_score => best = Some((score, seat)),
            None => best = Some((score, seat)),
            _ => {}
        }
    }
    let Some((_, seat)) = best else {
        return PlayerMask(0);
    };
    let mut mask = PlayerMask(0);
    mask.insert(PlayerId(seat as u16));
    mask
}

pub(crate) fn good_argmax_murder(ctx: &MurderCtx) -> PlayerId {
    let me = ctx.query.me.0 as usize;
    let cell = ctx.query.cell.0 as usize;
    let lowest = lowest_living(ctx.alive);
    let Some(demon) = ctx.query.cells.cell_obs[me][cell].demon_player else {
        return lowest;
    };
    let n = player_count(ctx.query.game);
    let mut best: Option<(OrderedF64, PlayerId)> = None;
    for seat in 0..n {
        let player = PlayerId(seat as u16);
        if !ctx.alive.contains(player) || player == demon {
            continue;
        }
        let score = good_credence(&ctx.query, player);
        match best {
            Some((best_score, _)) if score > best_score => best = Some((score, player)),
            None => best = Some((score, player)),
            _ => {}
        }
    }
    best.map(|(_, player)| player).unwrap_or(lowest)
}

fn demon_credence(ctx: &QueryCtx, seat: PlayerId) -> OrderedF64 {
    let phi = rosters_where(ctx.game, |roster| ctx.game.demon_of[roster] == seat);
    OrderedF64(credence(ctx.table, ctx.cells, ctx.me, ctx.cell, &phi))
}

fn good_credence(ctx: &QueryCtx, seat: PlayerId) -> OrderedF64 {
    let phi = rosters_where(ctx.game, |roster| {
        ctx.game
            .align_of
            .get(roster)
            .and_then(|row| row.get(seat.0 as usize))
            .is_some_and(|align| *align == Alignment::Good)
    });
    OrderedF64(credence(ctx.table, ctx.cells, ctx.me, ctx.cell, &phi))
}

/// Total order on finite scores. NaN sorts below every finite value.
#[derive(Copy, Clone, PartialEq)]
struct OrderedF64(f64);

impl PartialOrd for OrderedF64 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Eq for OrderedF64 {}

impl Ord for OrderedF64 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

fn rosters_where(game: &StaticGame, mut pred: impl FnMut(usize) -> bool) -> BitSet {
    let roster_count = game.demon_of.len();
    let ids = (0..roster_count)
        .filter(|roster| pred(*roster))
        .map(|roster| RosterId(roster as u32));
    BitSet::from_ids(roster_count, ids)
}

pub(crate) fn player_count(game: &StaticGame) -> usize {
    game.rosters
        .first()
        .map(|roster| roster.0.len())
        .or_else(|| game.align_of.first().map(Vec::len))
        .unwrap_or(0)
}

fn lowest_living(alive: PlayerMask) -> PlayerId {
    let bit = alive.0.trailing_zeros();
    if bit >= 64 {
        PlayerId(0)
    } else {
        PlayerId(bit as u16)
    }
}

impl Policy for LevelK {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        if self.level == 0 {
            panic!("level == 0");
        }
        let attributed = attributed_policy(self.level, self.base);
        let candidates = talk_candidates(ctx, pool);
        // Open silences are committed only when a later round speaks. Every Say
        // candidate replays the same open run, so do it once and score those
        // candidates from the committed prefix. Silence still drops the run.
        // Level 0 ignores the run length, so dropping it is the same score at
        // every length, including the tail check's `u32::MAX` probe.
        let silence_view = match &attributed {
            Attributed::Broadcast(_) => WorkingView {
                prefix: ctx.view.prefix.clone(),
                silent_run: 0,
                tail_established: ctx.view.tail_established,
                sets: ctx.view.sets.clone(),
            },
            Attributed::Search(_) => ctx.view.clone(),
        };
        let (opened_table, opened_view) = commit_open_silences(ctx, pool, &attributed);
        let mut best_action = TalkAction::Silence;
        let mut best_score = f64::NEG_INFINITY;
        let mut chosen = false;
        for action in candidates {
            let (table, view) = match action {
                TalkAction::Silence => (ctx.table, &silence_view),
                TalkAction::Say(_) => (&opened_table, &opened_view),
            };
            let score = talk_utility(ctx, pool, &attributed, action, table, view);
            if !chosen || OrderedF64(score) > OrderedF64(best_score) {
                chosen = true;
                best_score = score;
                best_action = action;
            }
        }
        best_action
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        if self.level == 0 {
            panic!("level == 0");
        }
        let n = player_count(ctx.game);
        let Some(limit) = u32::try_from(n)
            .ok()
            .and_then(|bits| 1u64.checked_shl(bits))
        else {
            return PlayerMask(0);
        };
        let attributed = attributed_policy(self.level, self.base);
        let mut best_mask = PlayerMask(0);
        let mut best_score = vote_utility(ctx, &attributed, best_mask);
        for bits in 1..limit {
            let mask = PlayerMask(bits);
            let score = vote_utility(ctx, &attributed, mask);
            if OrderedF64(score) > OrderedF64(best_score) {
                best_score = score;
                best_mask = mask;
            }
        }
        best_mask
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        if self.level == 0 {
            panic!("level == 0");
        }
        let n = player_count(ctx.query.game);
        let mut best: Option<(OrderedF64, PlayerId)> = None;
        for seat in 0..n {
            if seat >= 64 {
                break;
            }
            let player = PlayerId(seat as u16);
            if !ctx.alive.contains(player) {
                continue;
            }
            let score = OrderedF64(murder_utility(ctx, player));
            match best {
                Some((best_score, _)) if score > best_score => best = Some((score, player)),
                None => best = Some((score, player)),
                _ => {}
            }
        }
        best.map(|(_, player)| player).unwrap_or(PlayerId(0))
    }
}

/// Level `k` attributes level `k - 1`. Level 1 attributes `base`.
fn attributed_policy(level: u32, base: Level0) -> Attributed {
    if level <= 1 {
        Attributed::Broadcast(base)
    } else {
        Attributed::Search(LevelK {
            level: level - 1,
            base,
        })
    }
}

/// The policy snapshotted inside a level-k hypothetical. Never the same level.
enum Attributed {
    Broadcast(Level0),
    Search(LevelK),
}

impl Policy for Attributed {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        match self {
            Attributed::Broadcast(policy) => policy.talk(ctx, pool),
            Attributed::Search(policy) => policy.talk(ctx, pool),
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        match self {
            Attributed::Broadcast(policy) => policy.vote(ctx),
            Attributed::Search(policy) => policy.vote(ctx),
        }
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        match self {
            Attributed::Broadcast(policy) => policy.murder(ctx),
            Attributed::Search(policy) => policy.murder(ctx),
        }
    }
}

/// Acting cell plays `action`; every other row plays the attributed policy.
struct Held<'a> {
    lower: &'a Attributed,
    actor: PlayerId,
    cell: CellId,
    action: TalkAction,
}

impl Policy for Held<'_> {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        if ctx.me == self.actor && ctx.cell == self.cell {
            self.action
        } else {
            self.lower.talk(ctx, pool)
        }
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        self.lower.vote(ctx)
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        self.lower.murder(ctx)
    }
}

/// Silence, then the claim list. Banned ids are dropped. The earliest id wins a tie.
fn talk_candidates(ctx: &QueryCtx, pool: &mut SetPool) -> Vec<TalkAction> {
    let mut actions = vec![TalkAction::Silence];
    let mut seen = HashSet::new();
    let players = player_count(ctx.game);
    let characters = ctx.game.characters.len();
    for claim in generated_claims(players, characters) {
        let id = compile(&claim, ctx, pool);
        if !seen.insert(id.0) || is_banned(&ctx.view.prefix, ctx.me, id) {
            continue;
        }
        actions.push(TalkAction::Say(id));
    }
    actions
}

fn generated_claims(players: usize, characters: usize) -> Vec<Claim> {
    let atoms = claim_atoms(players, characters);
    let mut claims = Vec::new();
    claims.extend(atoms.iter().cloned());
    for atom in &atoms {
        claims.push(Claim::Not(Box::new(atom.clone())));
    }
    let signed = signed_atoms(&atoms);
    for left in 0..signed.len() {
        for right in (left + 1)..signed.len() {
            claims.push(Claim::And(vec![
                signed[left].clone(),
                signed[right].clone(),
            ]));
        }
    }
    for left in 0..signed.len() {
        for right in (left + 1)..signed.len() {
            claims.push(Claim::Or(vec![signed[left].clone(), signed[right].clone()]));
        }
    }
    for player in 0..players {
        for atom in &atoms {
            claims.push(Claim::Knows(
                PlayerId(player as u16),
                Box::new(atom.clone()),
            ));
        }
    }
    for player in 0..players {
        for atom in &atoms {
            claims.push(Claim::Certain(
                PlayerId(player as u16),
                Box::new(atom.clone()),
            ));
        }
    }
    claims
}

fn claim_atoms(players: usize, characters: usize) -> Vec<Claim> {
    let mut atoms = Vec::new();
    for player in 0..players {
        for character in 0..characters {
            atoms.push(Claim::SeatIs(
                PlayerId(player as u16),
                CharacterId(character as u16),
            ));
        }
    }
    for player in 0..players {
        atoms.push(Claim::SeatAlign(PlayerId(player as u16), Alignment::Good));
        atoms.push(Claim::SeatAlign(PlayerId(player as u16), Alignment::Evil));
    }
    for player in 0..players {
        atoms.push(Claim::SeatIsDemon(PlayerId(player as u16)));
    }
    for character in 0..characters {
        atoms.push(Claim::PredicateHolds(CharacterId(character as u16)));
    }
    atoms.push(Claim::OwnCell);
    atoms
}

fn signed_atoms(atoms: &[Claim]) -> Vec<Claim> {
    let mut signed = Vec::with_capacity(atoms.len() * 2);
    for atom in atoms {
        signed.push(atom.clone());
        signed.push(Claim::Not(Box::new(atom.clone())));
    }
    signed
}

fn talk_utility(
    ctx: &QueryCtx,
    pool: &mut SetPool,
    lower: &Attributed,
    action: TalkAction,
    start_table: &CellTable,
    start_view: &WorkingView,
) -> f64 {
    let support = ctx.table.positive_support(ctx.cells, ctx.me, ctx.cell);
    let mut total = 0.0;
    let mut mass = 0.0;
    let preexisting = vec![None; start_view.silent_run as usize];
    for roster in support.iter() {
        let weight = ctx.table.weight(ctx.me, roster);
        if weight == 0.0 {
            continue;
        }
        mass += weight;
        let utility = rollout(
            ctx.game,
            ctx.cells,
            pool,
            lower,
            ctx.me,
            ctx.cell,
            start_table.clone(),
            start_view.clone(),
            Some(action),
            preexisting.clone(),
            0,
            roster.0 as usize,
        );
        total += weight * utility;
    }
    if mass == 0.0 {
        0.0
    } else {
        total / mass
    }
}

/// Commit the open silent run the way a later broadcast would.
///
/// The holds are empty: this run happened before the candidate. Callers average
/// with the pre-commit weights and start a [`TalkAction::Say`] rollout here.
fn commit_open_silences(
    ctx: &QueryCtx,
    pool: &mut SetPool,
    lower: &Attributed,
) -> (CellTable, WorkingView) {
    let mut table = ctx.table.clone();
    let mut cursor = WorkingView {
        prefix: ctx.view.prefix.clone(),
        silent_run: 0,
        tail_established: false,
        sets: ctx.view.sets.clone(),
    };
    if ctx.view.silent_run == 0 {
        return (table, cursor);
    }
    let mut history = vec![belief_stamp(&table, ctx.cells)];
    let mut applied = 0u32;
    while applied < ctx.view.silent_run {
        update_with(
            &mut table,
            ctx.game,
            ctx.cells,
            pool,
            lower,
            None,
            ctx.me,
            ctx.cell,
            &cursor,
            &Statement::Silence,
        );
        cursor.prefix.0.push(Statement::Silence);
        applied += 1;
        let stamp = belief_stamp(&table, ctx.cells);
        if let Some(start) = history.iter().position(|old| old == &stamp) {
            let cycle = history.len() - start;
            let remaining = ctx.view.silent_run - applied;
            let extra = (remaining as usize) % cycle;
            for _ in 0..extra {
                update_with(
                    &mut table,
                    ctx.game,
                    ctx.cells,
                    pool,
                    lower,
                    None,
                    ctx.me,
                    ctx.cell,
                    &cursor,
                    &Statement::Silence,
                );
                cursor.prefix.0.push(Statement::Silence);
            }
            break;
        }
        history.push(stamp);
    }
    (table, cursor)
}

fn belief_stamp(table: &CellTable, cells: &CellPartition) -> Vec<u64> {
    let mut stamp = Vec::new();
    for player in 0..table.player_count() {
        let seat = PlayerId(player as u16);
        for roster in 0..table.roster_count() {
            stamp.push(table.log_weight(seat, RosterId(roster as u32)).to_bits());
        }
        let cell_count = cells.members.get(player).map(Vec::len).unwrap_or(0);
        for cell in 0..cell_count {
            stamp.push(u64::from(table.model_failed(seat, CellId(cell as u32))));
        }
    }
    stamp
}

/// Bound on hypothetical stages. Level 0 speaks at most once per cell.
const LOOKAHEAD_LIMIT: u32 = 48;

/// Utility of `roster` if it is the true world, averaging speaker draws.
fn rollout(
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    lower: &Attributed,
    actor: PlayerId,
    actor_cell: CellId,
    mut table: CellTable,
    mut view: WorkingView,
    hold: Option<TalkAction>,
    mut silence_holds: Vec<Option<TalkAction>>,
    steps: u32,
    roster: usize,
) -> f64 {
    if steps > LOOKAHEAD_LIMIT {
        panic!("level-k lookahead did not establish the tail");
    }
    if view.tail_established {
        return terminal_utility_at(game, cells, &table, &view, lower, roster, actor);
    }

    let submissions = match hold {
        Some(action) => {
            let held = Held {
                lower,
                actor,
                cell: actor_cell,
                action,
            };
            occupied_submissions(game, cells, &table, &view, pool, &held, roster)
        }
        None => occupied_submissions(game, cells, &table, &view, pool, lower, roster),
    };
    let speakers = speaker_draws(&submissions);
    if speakers.is_empty() {
        view.silent_run = view.silent_run.saturating_add(1);
        silence_holds.push(hold);
        let stages_used = visible_stages(&view);
        let stage_cap = stages_used.saturating_add(1);
        let check = tail_check(
            game,
            cells,
            pool,
            lower,
            &table,
            &view,
            roster,
            stage_cap,
            stages_used,
        );
        match check {
            TailCheck::WouldSpeak => {
                return rollout(
                    game,
                    cells,
                    pool,
                    lower,
                    actor,
                    actor_cell,
                    table,
                    view,
                    None,
                    silence_holds,
                    steps + 1,
                    roster,
                );
            }
            TailCheck::Cap => panic!("level-k lookahead did not establish the tail"),
            TailCheck::Established => {}
        }
        let tail_view = WorkingView {
            prefix: view.prefix,
            silent_run: 0,
            tail_established: false,
            sets: view.sets.clone(),
        };
        let _ = update_on_tail(
            &mut table,
            game,
            cells,
            pool,
            lower,
            &tail_view,
            stage_cap,
            stages_used,
        );
        let vote_view = WorkingView {
            prefix: tail_view.prefix,
            silent_run: 0,
            tail_established: true,
            sets: tail_view.sets.clone(),
        };
        return terminal_utility_at(game, cells, &table, &vote_view, lower, roster, actor);
    }

    let share = 1.0 / speakers.len() as f64;
    let mut expected = 0.0;
    for (speaker, message) in speakers {
        let statement = Statement::Said {
            player: speaker,
            message,
        };
        let mut next_table = table.clone();
        let next_view = commit_broadcast(
            &mut next_table,
            game,
            cells,
            pool,
            lower,
            actor,
            actor_cell,
            &view,
            &silence_holds,
            hold,
            statement,
        );
        expected += share
            * rollout(
                game,
                cells,
                pool,
                lower,
                actor,
                actor_cell,
                next_table,
                next_view,
                None,
                Vec::new(),
                steps + 1,
                roster,
            );
    }
    expected
}

fn speaker_draws(submissions: &[TalkAction]) -> Vec<(PlayerId, SetId)> {
    submissions
        .iter()
        .enumerate()
        .filter_map(|(seat, action)| match action {
            TalkAction::Say(message) => Some((PlayerId(seat as u16), *message)),
            TalkAction::Silence => None,
        })
        .collect()
}

fn occupied_submissions(
    game: &StaticGame,
    cells: &CellPartition,
    table: &CellTable,
    view: &WorkingView,
    pool: &mut SetPool,
    policy: &dyn Policy,
    roster: usize,
) -> Vec<TalkAction> {
    let n = player_count(game);
    let mut submissions = Vec::with_capacity(n);
    for seat in 0..n {
        let ctx = seat_ctx(
            game,
            cells,
            table,
            view,
            PlayerId(seat as u16),
            cells.cell_id[seat][roster],
        );
        submissions.push(policy.talk(&ctx, pool));
    }
    submissions
}

fn commit_broadcast(
    table: &mut CellTable,
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    lower: &Attributed,
    actor: PlayerId,
    actor_cell: CellId,
    view: &WorkingView,
    silence_holds: &[Option<TalkAction>],
    said_hold: Option<TalkAction>,
    said: Statement,
) -> WorkingView {
    let mut cursor = WorkingView {
        prefix: view.prefix.clone(),
        silent_run: 0,
        tail_established: false,
        sets: view.sets.clone(),
    };
    for index in 0..view.silent_run as usize {
        let hold = silence_holds.get(index).copied().flatten();
        update_with(
            table,
            game,
            cells,
            pool,
            lower,
            hold,
            actor,
            actor_cell,
            &cursor,
            &Statement::Silence,
        );
        cursor.prefix.0.push(Statement::Silence);
    }
    update_with(
        table, game, cells, pool, lower, said_hold, actor, actor_cell, &cursor, &said,
    );
    cursor.prefix.0.push(said);
    cursor
}

fn update_with(
    table: &mut CellTable,
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    lower: &Attributed,
    hold: Option<TalkAction>,
    actor: PlayerId,
    actor_cell: CellId,
    view: &WorkingView,
    statement: &Statement,
) {
    if let Some(action) = hold {
        let held = Held {
            lower,
            actor,
            cell: actor_cell,
            action,
        };
        let _ = update_on_statement(table, game, cells, pool, &held, view, statement);
    } else {
        let _ = update_on_statement(table, game, cells, pool, lower, view, statement);
    }
}

fn tail_check(
    game: &StaticGame,
    cells: &CellPartition,
    pool: &mut SetPool,
    lower: &Attributed,
    table: &CellTable,
    view: &WorkingView,
    roster: usize,
    stage_cap: u32,
    stages_used: u32,
) -> TailCheck {
    let n = player_count(game);
    let occupied: Vec<(PlayerId, CellId)> = (0..n)
        .map(|seat| (PlayerId(seat as u16), cells.cell_id[seat][roster]))
        .collect();
    let tables = vec![table.clone(); n];
    let policies: Vec<&dyn Policy> = (0..n).map(|_| lower as &dyn Policy).collect();
    occupied_cells_stay_silent(
        game,
        cells,
        pool,
        &occupied,
        &tables,
        &policies,
        &policies,
        view,
        stage_cap,
        stages_used,
    )
}

/// Prefix length plus the uncommitted silent run.
fn visible_stages(view: &WorkingView) -> u32 {
    let prefix = u32::try_from(view.prefix.0.len()).unwrap_or(u32::MAX);
    prefix.saturating_add(view.silent_run)
}

fn terminal_utility_at(
    game: &StaticGame,
    cells: &CellPartition,
    table: &CellTable,
    view: &WorkingView,
    lower: &Attributed,
    roster: usize,
    actor: PlayerId,
) -> f64 {
    let (executed, murdered) = read_outcome(game, cells, table, view, lower, roster);
    outcome_utility(game, roster, actor, executed, murdered)
}

fn read_outcome(
    game: &StaticGame,
    cells: &CellPartition,
    table: &CellTable,
    view: &WorkingView,
    lower: &dyn Policy,
    roster: usize,
) -> (Option<PlayerId>, Option<PlayerId>) {
    let n = player_count(game);
    let mut ballots = Vec::with_capacity(n);
    for seat in 0..n {
        let ctx = seat_ctx(
            game,
            cells,
            table,
            view,
            PlayerId(seat as u16),
            cells.cell_id[seat][roster],
        );
        ballots.push(lower.vote(&ctx));
    }
    let executed = execution_result(&ballots, n);
    let murdered = read_murder(game, cells, table, view, lower, roster, executed);
    (executed, murdered)
}

fn read_murder(
    game: &StaticGame,
    cells: &CellPartition,
    table: &CellTable,
    view: &WorkingView,
    lower: &dyn Policy,
    roster: usize,
    executed: Option<PlayerId>,
) -> Option<PlayerId> {
    let demon = game.demon_of[roster];
    if executed == Some(demon) {
        return None;
    }
    let n = player_count(game);
    let mut alive = PlayerMask::full(n);
    if let Some(dead) = executed {
        if dead.0 < 64 {
            alive.remove(dead);
        }
    }
    let query = seat_ctx(
        game,
        cells,
        table,
        view,
        demon,
        cells.cell_id[demon.0 as usize][roster],
    );
    Some(lower.murder(&MurderCtx {
        query,
        executed,
        alive,
    }))
}

fn vote_utility(ctx: &QueryCtx, lower: &Attributed, mask: PlayerMask) -> f64 {
    average_over_cell(ctx, |roster| {
        let n = player_count(ctx.game);
        let mut ballots = Vec::with_capacity(n);
        for seat in 0..n {
            if seat == ctx.me.0 as usize {
                ballots.push(mask);
                continue;
            }
            let query = seat_ctx(
                ctx.game,
                ctx.cells,
                ctx.table,
                ctx.view,
                PlayerId(seat as u16),
                ctx.cells.cell_id[seat][roster],
            );
            ballots.push(lower.vote(&query));
        }
        let executed = execution_result(&ballots, n);
        let murdered = read_murder(
            ctx.game, ctx.cells, ctx.table, ctx.view, lower, roster, executed,
        );
        outcome_utility(ctx.game, roster, ctx.me, executed, murdered)
    })
}

fn murder_utility(ctx: &MurderCtx, target: PlayerId) -> f64 {
    average_over_cell(&ctx.query, |roster| {
        let demon = ctx.query.game.demon_of[roster];
        let murdered = if ctx.executed == Some(demon) {
            None
        } else {
            Some(target)
        };
        outcome_utility(ctx.query.game, roster, ctx.query.me, ctx.executed, murdered)
    })
}

fn average_over_cell(ctx: &QueryCtx, mut utility_at: impl FnMut(usize) -> f64) -> f64 {
    let support = ctx.table.positive_support(ctx.cells, ctx.me, ctx.cell);
    let mut total = 0.0;
    let mut mass = 0.0;
    for roster in support.iter() {
        let weight = ctx.table.weight(ctx.me, roster);
        if weight == 0.0 {
            continue;
        }
        mass += weight;
        total += weight * utility_at(roster.0 as usize);
    }
    if mass == 0.0 {
        0.0
    } else {
        total / mass
    }
}

fn outcome_utility(
    game: &StaticGame,
    roster: usize,
    actor: PlayerId,
    executed: Option<PlayerId>,
    murdered: Option<PlayerId>,
) -> f64 {
    let score =
        terminal_score(game, RosterId(roster as u32), executed, murdered).unwrap_or_else(|error| {
            panic!(
                "hypothesized terminal score {executed:?} {murdered:?} roster {roster}: {error:?}"
            )
        });
    utilities(game, RosterId(roster as u32), score)[actor.0 as usize]
}

fn seat_ctx<'a>(
    game: &'a StaticGame,
    cells: &'a CellPartition,
    table: &'a CellTable,
    view: &'a WorkingView,
    me: PlayerId,
    cell: CellId,
) -> QueryCtx<'a> {
    QueryCtx {
        game,
        cells,
        table,
        view,
        me,
        cell,
    }
}

impl Policy for SubmitUntilPublished {
    fn talk(&self, ctx: &QueryCtx, _pool: &mut SetPool) -> TalkAction {
        if is_banned(&ctx.view.prefix, ctx.me, self.message) {
            TalkAction::Silence
        } else {
            TalkAction::Say(self.message)
        }
    }

    fn vote(&self, _ctx: &QueryCtx) -> PlayerMask {
        PlayerMask(0)
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        lowest_living(ctx.alive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::belief::CellTable;
    use crate::cells::{CellPartition, Observation};
    use crate::game::{Character, Roster};
    use crate::ids::{CellId, CharacterId};
    use crate::transcript::{Statement, Transcript, WorkingView};

    fn character(name: &str, alignment: Alignment, demon: bool) -> Character {
        Character {
            name: name.to_string(),
            alignment,
            demon,
            predicate: BitSet::from_ids(6, Vec::<RosterId>::new()),
        }
    }

    fn obs(demon: Option<PlayerId>) -> Observation {
        Observation {
            character: CharacterId(0),
            predicate_holds: false,
            demon_player: demon,
        }
    }

    /// Six-roster example from Representation.md. `PlayerId(0)` is P1.
    fn six() -> (StaticGame, CellPartition, CellTable) {
        let seats = [
            [0u16, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        let demons = [0u16, 0, 1, 2, 1, 2];
        let rosters = seats
            .iter()
            .map(|row| Roster(row.iter().copied().map(CharacterId).collect()))
            .collect();
        let align_of = seats
            .iter()
            .map(|row| {
                row.iter()
                    .map(|id| {
                        if *id == 0 {
                            Alignment::Evil
                        } else {
                            Alignment::Good
                        }
                    })
                    .collect()
            })
            .collect();
        let game = StaticGame {
            characters: vec![
                character("D", Alignment::Evil, true),
                character("X", Alignment::Good, false),
                character("Y", Alignment::Good, false),
            ],
            rosters,
            char_of: seats
                .iter()
                .map(|row| row.iter().copied().map(CharacterId).collect())
                .collect(),
            align_of,
            demon_of: demons.iter().copied().map(PlayerId).collect(),
            good_count: vec![2; 6],
            evil_count: vec![1; 6],
        };
        let cell_id = vec![
            vec![0u32, 0, 1, 1, 2, 2],
            vec![0, 1, 2, 3, 2, 0],
            vec![0, 1, 2, 3, 1, 3],
        ];
        let member_lists = [
            vec![vec![0u32, 1], vec![2, 3], vec![4, 5]],
            vec![vec![0, 5], vec![1], vec![2, 4], vec![3]],
            vec![vec![0], vec![1, 4], vec![2], vec![3, 5]],
        ];
        let members = member_lists
            .iter()
            .map(|cells| {
                cells
                    .iter()
                    .map(|ids| BitSet::from_ids(6, ids.iter().copied().map(RosterId)))
                    .collect()
            })
            .collect();
        let cell_obs = vec![
            vec![obs(Some(PlayerId(0))), obs(None), obs(None)],
            vec![obs(None), obs(None), obs(Some(PlayerId(1))), obs(None)],
            vec![obs(None), obs(None), obs(None), obs(Some(PlayerId(2)))],
        ];
        let cells = CellPartition {
            cell_id: cell_id
                .into_iter()
                .map(|row| row.into_iter().map(CellId).collect())
                .collect(),
            members,
            cell_obs,
        };
        let mut weights = vec![vec![0.0; 6]; 3];
        for (player, cells_of) in member_lists.iter().enumerate() {
            for ids in cells_of {
                let share = 1.0 / ids.len() as f64;
                for id in ids {
                    weights[player][*id as usize] = share;
                }
            }
        }
        let table = CellTable::from_weights(&weights);
        (game, cells, table)
    }

    fn ctx<'a>(
        game: &'a StaticGame,
        cells: &'a CellPartition,
        table: &'a CellTable,
        view: &'a WorkingView,
        me: PlayerId,
        cell: u32,
    ) -> QueryCtx<'a> {
        QueryCtx {
            game,
            cells,
            table,
            view,
            me,
            cell: CellId(cell),
        }
    }

    #[test]
    fn level0_on_the_six_roster_cells() {
        let (game, cells, table) = six();
        let view = WorkingView::default();
        let mut pool = SetPool::new();

        let p2 = ctx(&game, &cells, &table, &view, PlayerId(1), 3);
        assert_eq!(Level0::BroadcastCell.vote(&p2), {
            let mut mask = PlayerMask(0);
            mask.insert(PlayerId(2));
            mask
        });

        let p1 = ctx(&game, &cells, &table, &view, PlayerId(0), 1);
        assert_eq!(Level0::Silent.vote(&p1), {
            let mut mask = PlayerMask(0);
            mask.insert(PlayerId(1));
            mask
        });

        let demon = ctx(&game, &cells, &table, &view, PlayerId(2), 3);
        assert_eq!(Level0::BroadcastCell.vote(&demon), {
            let mut mask = PlayerMask(0);
            mask.insert(PlayerId(2));
            mask
        });

        let said = Level0::BroadcastCell.talk(&p2, &mut pool);
        let TalkAction::Say(id) = said else {
            panic!("P2 announces the cell, got {said:?}");
        };
        assert_eq!(pool.get(id), &BitSet::from_ids(6, [RosterId(3)]));
        let banned = WorkingView {
            prefix: Transcript(vec![Statement::Said {
                player: PlayerId(1),
                message: id,
            }]),
            silent_run: 0,
            tail_established: false,
            sets: Vec::new(),
        };
        let p2_banned = ctx(&game, &cells, &table, &banned, PlayerId(1), 3);
        assert_eq!(
            Level0::BroadcastCell.talk(&p2_banned, &mut pool),
            TalkAction::Silence
        );
        assert_eq!(Level0::Silent.talk(&p2, &mut pool), TalkAction::Silence);
        assert_eq!(pool.len(), 1);

        let murder = Level0::Silent.murder(&MurderCtx {
            query: demon,
            executed: None,
            alive: PlayerMask::full(3),
        });
        assert_eq!(murder, PlayerId(0));
    }

    #[test]
    fn good_cell_murder_is_the_lowest_living_seat() {
        let game = StaticGame {
            characters: vec![character("X", Alignment::Good, false)],
            rosters: vec![Roster(vec![CharacterId(0); 3])],
            char_of: vec![vec![CharacterId(0); 3]],
            align_of: vec![vec![Alignment::Evil, Alignment::Evil, Alignment::Good]],
            demon_of: vec![PlayerId(2)],
            good_count: vec![1],
            evil_count: vec![2],
        };
        let cells = CellPartition {
            cell_id: vec![vec![CellId(0)]; 3],
            members: vec![vec![BitSet::from_ids(1, [RosterId(0)])]; 3],
            cell_obs: vec![vec![obs(None)]; 3],
        };
        let table = CellTable::from_weights(&[vec![1.0], vec![1.0], vec![1.0]]);
        let view = WorkingView::default();
        let query = ctx(&game, &cells, &table, &view, PlayerId(0), 0);
        let murder = Level0::Silent.murder(&MurderCtx {
            query,
            executed: None,
            alive: PlayerMask::full(3),
        });
        assert_eq!(murder, PlayerId(0));
    }
}

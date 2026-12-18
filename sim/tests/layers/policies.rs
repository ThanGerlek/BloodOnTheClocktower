//! Level 0, the phase-lock script, and level-k's candidate bound.

use sim::{
    compile, play, Alignment, CellId, CellTable, Claim, Level0, LevelK, MurderCtx, PlayerId,
    PlayerMask, Policy, QueryCtx, ScriptedDraw, SeatSpec, SetId, SetPool, Statement,
    SubmitUntilPublished, TalkAction, Transcript, WorkingView,
};

use crate::common::{
    four_seat, id_set, murder_seat0, pid, silent_talk, six, six_cells, uniform_weights, FnPolicy,
};

struct SayUntilBroadcast {
    message: SetId,
}

impl Policy for SayUntilBroadcast {
    fn talk(&self, ctx: &QueryCtx, _pool: &mut SetPool) -> TalkAction {
        if ctx.me != pid(0) {
            return TalkAction::Silence;
        }
        let published = ctx.view.prefix.0.iter().any(|statement| {
            matches!(
                statement,
                Statement::Said {
                    player,
                    message: said,
                } if *player == ctx.me && *said == self.message
            )
        });
        if published {
            TalkAction::Silence
        } else {
            TalkAction::Say(self.message)
        }
    }

    fn vote(&self, _ctx: &QueryCtx) -> PlayerMask {
        PlayerMask(1)
    }

    fn murder(&self, _ctx: &MurderCtx) -> PlayerId {
        pid(0)
    }
}

fn vote_player_zero(_ctx: &QueryCtx) -> PlayerMask {
    PlayerMask(1)
}

fn ctx<'a>(
    game: &'a sim::StaticGame,
    cells: &'a sim::CellPartition,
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

fn murder_of<'a>(
    query: QueryCtx<'a>,
    executed: Option<PlayerId>,
    alive: PlayerMask,
) -> MurderCtx<'a> {
    MurderCtx {
        query,
        executed,
        alive,
    }
}

#[test]
fn level0_silent_stays_silent_and_breaks_vote_ties_by_lowest_player() {
    let game = six();
    let cells = six_cells();
    let mut weights = uniform_weights(&cells);
    for roster in 0..6 {
        if roster != 2 && roster != 3 {
            weights[0][roster] = 0.0;
        }
    }
    let table = CellTable::from_weights(&weights);
    let view = WorkingView::default();
    let query = ctx(&game, &cells, &table, &view, pid(0), CellId(1));
    let mut pool = SetPool::new();
    assert_eq!(Level0::Silent.talk(&query, &mut pool), TalkAction::Silence);
    assert!(pool.is_empty());
    assert_eq!(Level0::Silent.vote(&query), PlayerMask(1 << 1));
    assert_eq!(Level0::BroadcastCell.vote(&query), PlayerMask(1 << 1));

    weights[0][2] = 0.0;
    weights[0][3] = 1.0;
    let decisive = CellTable::from_weights(&weights);
    let query = ctx(&game, &cells, &decisive, &view, pid(0), CellId(1));
    assert_eq!(Level0::Silent.vote(&query), PlayerMask(1 << 2));
}

#[test]
fn level0_broadcasts_the_queried_cell_once() {
    let game = six();
    let cells = six_cells();
    let table = CellTable::from_weights(&uniform_weights(&cells));
    let view = WorkingView::default();
    let mut pool = SetPool::new();
    let true_cell = ctx(&game, &cells, &table, &view, pid(0), CellId(1));
    let said = Level0::BroadcastCell.talk(&true_cell, &mut pool);
    let TalkAction::Say(id) = said else {
        panic!("first talk broadcasts the cell");
    };
    assert_eq!(
        pool.get(id)
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    let banned = WorkingView {
        prefix: Transcript(vec![Statement::Said {
            player: pid(0),
            message: id,
        }]),
        silent_run: 0,
        tail_established: false,
        sets: Vec::new(),
    };
    let again = ctx(&game, &cells, &table, &banned, pid(0), CellId(1));
    assert_eq!(
        Level0::BroadcastCell.talk(&again, &mut pool),
        TalkAction::Silence
    );

    let other = ctx(&game, &cells, &table, &view, pid(1), CellId(2));
    let TalkAction::Say(other_id) = Level0::BroadcastCell.talk(&other, &mut pool) else {
        panic!("counterfactual row broadcasts that row");
    };
    assert_eq!(
        pool.get(other_id)
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>(),
        vec![2, 4]
    );
    assert_ne!(id, other_id);
}

#[test]
fn level0_murder_excludes_the_demon_named_by_the_queried_observation() {
    let game = four_seat();
    let cells = sim::partition(&game);
    let width = game.rosters.len();
    let mut weights = vec![vec![0.0; width]; 4];
    weights[1][0] = 1.0;
    let table = CellTable::from_weights(&weights);
    let cell = cells.cell_id[1][0];
    let view = WorkingView {
        prefix: Transcript::default(),
        silent_run: 0,
        tail_established: true,
        sets: Vec::new(),
    };
    let query = ctx(&game, &cells, &table, &view, pid(1), cell);
    assert_eq!(query_obs_demon(&cells, 1, 0), Some(pid(0)));
    let target = Level0::Silent.murder(&murder_of(query, None, PlayerMask::full(4)));
    assert_eq!(target, pid(2));
}

fn query_obs_demon(cells: &sim::CellPartition, player: usize, roster: usize) -> Option<PlayerId> {
    let cell = cells.cell_id[player][roster];
    cells.cell_obs[player][cell.0 as usize].demon_player
}

#[test]
fn submit_until_published_then_goes_silent() {
    let game = six();
    let cells = six_cells();
    let table = CellTable::from_weights(&uniform_weights(&cells));
    let open = WorkingView::default();
    let query = ctx(&game, &cells, &table, &open, pid(0), CellId(0));
    let script = SubmitUntilPublished { message: SetId(4) };
    let mut pool = SetPool::new();
    assert_eq!(script.talk(&query, &mut pool), TalkAction::Say(SetId(4)));
    assert_eq!(script.vote(&query), PlayerMask(0));
    let alive = PlayerMask(0b1010);
    assert_eq!(
        script.murder(&murder_of(query, Some(pid(0)), alive)),
        pid(1)
    );

    let published = WorkingView {
        prefix: Transcript(vec![Statement::Said {
            player: pid(0),
            message: SetId(4),
        }]),
        silent_run: 0,
        tail_established: false,
        sets: Vec::new(),
    };
    let banned = ctx(&game, &cells, &table, &published, pid(0), CellId(0));
    assert_eq!(script.talk(&banned, &mut pool), TalkAction::Silence);
    let other = ctx(&game, &cells, &table, &published, pid(1), CellId(0));
    assert_eq!(script.talk(&other, &mut pool), TalkAction::Say(SetId(4)));
}

#[test]
#[should_panic(expected = "level == 0")]
fn level_k_rejects_level_zero() {
    let game = six();
    let cells = six_cells();
    let table = CellTable::from_weights(&uniform_weights(&cells));
    let view = WorkingView::default();
    let query = ctx(&game, &cells, &table, &view, pid(0), CellId(0));
    let mut pool = SetPool::new();
    let _ = LevelK::new(0).talk(&query, &mut pool);
}

#[test]
fn level_k_talk_stays_inside_the_generator() {
    let game = six();
    let cells = six_cells();
    let table = CellTable::from_weights(&uniform_weights(&cells));
    let view = WorkingView::default();
    let query = ctx(&game, &cells, &table, &view, pid(0), CellId(1));
    let mut pool = SetPool::new();
    let action = LevelK::new(1).talk(&query, &mut pool);
    let allowed = generator_ids(&query, &mut pool);
    match action {
        TalkAction::Silence => {}
        TalkAction::Say(id) => assert!(
            allowed.contains(&id),
            "set {} is outside the claim generator",
            id.0
        ),
    }
}

fn generator_ids(ctx: &QueryCtx, pool: &mut SetPool) -> Vec<SetId> {
    let mut ids = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for claim in talk_claims(ctx.game.rosters[0].0.len(), ctx.game.characters.len()) {
        let id = compile(&claim, ctx, pool);
        if seen.insert(id.0) {
            ids.push(id);
        }
    }
    ids
}

fn talk_claims(players: usize, characters: usize) -> Vec<Claim> {
    let atoms = atoms(players, characters);
    let mut claims = Vec::new();
    claims.extend(atoms.iter().cloned());
    for atom in &atoms {
        claims.push(Claim::Not(Box::new(atom.clone())));
    }
    let signed = signed_atoms(&atoms);
    for i in 0..signed.len() {
        for j in (i + 1)..signed.len() {
            claims.push(Claim::And(vec![signed[i].clone(), signed[j].clone()]));
        }
    }
    for i in 0..signed.len() {
        for j in (i + 1)..signed.len() {
            claims.push(Claim::Or(vec![signed[i].clone(), signed[j].clone()]));
        }
    }
    for player in 0..players {
        for atom in &atoms {
            claims.push(Claim::Knows(pid(player as u16), Box::new(atom.clone())));
        }
    }
    for player in 0..players {
        for atom in &atoms {
            claims.push(Claim::Certain(pid(player as u16), Box::new(atom.clone())));
        }
    }
    claims
}

fn atoms(players: usize, characters: usize) -> Vec<Claim> {
    let mut atoms = Vec::new();
    for player in 0..players {
        for character in 0..characters {
            atoms.push(Claim::SeatIs(
                pid(player as u16),
                sim::CharacterId(character as u16),
            ));
        }
    }
    for player in 0..players {
        atoms.push(Claim::SeatAlign(pid(player as u16), Alignment::Good));
        atoms.push(Claim::SeatAlign(pid(player as u16), Alignment::Evil));
    }
    for player in 0..players {
        atoms.push(Claim::SeatIsDemon(pid(player as u16)));
    }
    for character in 0..characters {
        atoms.push(Claim::PredicateHolds(sim::CharacterId(character as u16)));
    }
    atoms.push(Claim::OwnCell);
    atoms
}

fn signed_atoms(atoms: &[Claim]) -> Vec<Claim> {
    let mut signed = Vec::new();
    for atom in atoms {
        signed.push(atom.clone());
        signed.push(Claim::Not(Box::new(atom.clone())));
    }
    signed
}

#[test]
fn the_true_policy_speaks_and_the_attributed_policy_fills_the_table() {
    let game = six();
    let mut pool = SetPool::new();
    let message = pool.intern(id_set(6, &[1, 2]));
    let true_policy = SayUntilBroadcast { message };
    let attributed = FnPolicy {
        talk_fn: silent_talk,
        vote_fn: vote_player_zero,
        murder_fn: murder_seat0,
    };
    let seats: Vec<SeatSpec> = (0..3)
        .map(|_| SeatSpec {
            true_policy: &true_policy,
            attributed_policy: &attributed,
            true_level: 1,
            attributes: 0,
        })
        .collect();
    let mut draw = ScriptedDraw::new(vec![0, 0]);
    let run = play(&game, &mut pool, &seats, &mut draw, 8).expect("play");
    let sim::Run::Completed(done) = run else {
        panic!("the true policy goes silent after the broadcast");
    };
    assert_eq!(
        done.prefix.0,
        vec![Statement::Said {
            player: pid(0),
            message,
        }]
    );
    assert_eq!(done.agents[0].true_level, 1);
    assert_eq!(done.agents[0].attributes, 0);
    assert!(done.agents[0]
        .table
        .model_failed(pid(0), done.agents[0].cell));
    assert!(
        done.agents[0].table.weight(pid(0), sim::RosterId(0)) > 0.0,
        "a model failure restores the pre-statement weight"
    );
}

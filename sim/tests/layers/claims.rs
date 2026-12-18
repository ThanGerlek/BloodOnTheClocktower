//! Claim compilation and publication-stable set ids.

use sim::{compile, Alignment, CellId, CellTable, Claim, PlayerId, QueryCtx, SetPool, WorkingView};

use crate::common::{id_set, pid, six, six_cells, uniform_weights};

fn context<'a>(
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

#[test]
fn compile_atoms_and_keeps_the_id_when_the_table_changes() {
    let game = six();
    let cells = six_cells();
    let table = CellTable::from_weights(&uniform_weights(&cells));
    let view = WorkingView::default();
    let ctx = context(&game, &cells, &table, &view, pid(0), CellId(1));
    let mut pool = SetPool::new();

    let demon = compile(&Claim::SeatIsDemon(pid(0)), &ctx, &mut pool);
    assert_eq!(
        pool.get(demon)
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    let evil = compile(&Claim::SeatAlign(pid(0), Alignment::Evil), &ctx, &mut pool);
    assert_eq!(demon, evil);

    let own = compile(&Claim::OwnCell, &ctx, &mut pool);
    assert_eq!(
        pool.get(own)
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );

    let knows = compile(
        &Claim::Knows(
            pid(2),
            Box::new(Claim::Not(Box::new(Claim::SeatIsDemon(pid(0))))),
        ),
        &ctx,
        &mut pool,
    );
    let certain = compile(
        &Claim::Certain(
            pid(2),
            Box::new(Claim::Not(Box::new(Claim::SeatIsDemon(pid(0))))),
        ),
        &ctx,
        &mut pool,
    );
    assert_eq!(knows, certain, "equal extensions are one id");

    // Cell {1, 4} straddles the claim. Zeroing roster 1 leaves support {4},
    // so certainty becomes true at both rosters and the compiled id changes.
    let mut shifted = uniform_weights(&cells);
    shifted[2][1] = 0.0;
    shifted[2][4] = 1.0;
    let later = CellTable::from_weights(&shifted);
    let later_ctx = context(&game, &cells, &later, &view, pid(0), CellId(1));
    let certain_later = compile(
        &Claim::Certain(
            pid(2),
            Box::new(Claim::Not(Box::new(Claim::SeatIsDemon(pid(0))))),
        ),
        &later_ctx,
        &mut pool,
    );
    assert_ne!(certain, certain_later);
    assert_eq!(
        pool.get(certain)
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>(),
        pool.get(knows)
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>()
    );
}

#[test]
fn demon_hood_and_alignment_differ_on_the_four_seat_slice() {
    let game = crate::common::four_seat();
    let cells = sim::partition(&game);
    let table = CellTable::from_weights(&vec![vec![1.0; game.rosters.len()]; 4]);
    let view = WorkingView::default();
    let ctx = context(&game, &cells, &table, &view, pid(1), CellId(0));
    let mut pool = SetPool::new();
    let demon = compile(&Claim::SeatIsDemon(pid(1)), &ctx, &mut pool);
    let evil = compile(&Claim::SeatAlign(pid(1), Alignment::Evil), &ctx, &mut pool);
    assert_ne!(pool.get(demon), pool.get(evil));
    assert_eq!(pool.get(demon).iter().count(), 0);
    let _ = id_set(7, &[0, 1, 6]);
    assert_eq!(
        pool.get(evil)
            .iter()
            .map(|roster| roster.0)
            .collect::<Vec<_>>(),
        vec![0, 1, 6]
    );
}

#[test]
fn the_engine_accepts_a_set_id_from_outside_the_claim_language() {
    let game = six();
    let mut pool = SetPool::new();
    let foreign = pool.intern(id_set(6, &[0, 2, 4]));
    let script = crate::common::PlayScript {
        roster_index: 0,
        rounds: vec![crate::common::RoundScript {
            submissions: vec![
                sim::TalkAction::Say(foreign),
                sim::TalkAction::Silence,
                sim::TalkAction::Silence,
            ],
            speaker: 0,
        }],
        votes: vec![crate::common::mask_of(&[0]); 3],
        murder: pid(0),
    };
    let run = crate::common::run_script(&game, &script, 8).expect("arbitrary set");
    let sim::Run::Completed(play) = run else {
        panic!("{}", crate::common::run_summary(&run));
    };
    assert_eq!(
        play.prefix.0,
        vec![sim::Statement::Said {
            player: pid(0),
            message: foreign,
        }]
    );
    assert!(sim::is_banned(&play.prefix, pid(0), foreign));
    assert!(!sim::is_banned(&play.prefix, pid(1), foreign));
}

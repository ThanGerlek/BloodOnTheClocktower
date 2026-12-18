//! `play_driven` matches `play`, and an uncommitted seat holds the tail open.

use sim::{
    play, play_driven, DrivenSeat, DriverError, Level0, MurderCtx, PlayerId, PlayerMask, Policy,
    Run, ScriptedDraw, SeatSpec, SeatTurn, SetPool, StageDriver, StubPolicy, TalkAction,
};

use crate::common::six;

struct Forward {
    policy: Level0,
}

impl StageDriver for Forward {
    fn talk(
        &mut self,
        seats: &[SeatTurn<'_>],
        pool: &mut SetPool,
    ) -> Result<Vec<TalkAction>, DriverError> {
        Ok(seats
            .iter()
            .map(|turn| self.policy.talk(&turn.query, pool))
            .collect())
    }

    fn blocks_tail(&self, _seat: usize) -> bool {
        false
    }

    fn vote(&mut self, seats: &[SeatTurn<'_>]) -> Result<Vec<PlayerMask>, DriverError> {
        Ok(seats
            .iter()
            .map(|turn| self.policy.vote(&turn.query))
            .collect())
    }

    fn execution(
        &mut self,
        _executed: Option<PlayerId>,
        _alive: PlayerMask,
    ) -> Result<(), DriverError> {
        Ok(())
    }

    fn murder(&mut self, turn: &sim::MurderTurn<'_>) -> Result<PlayerId, DriverError> {
        Ok(self.policy.murder(&MurderCtx {
            query: turn.query,
            executed: turn.executed,
            alive: turn.alive,
        }))
    }

    fn finished(&mut self, _run: &Run) {}
}

struct Gate {
    block_human: bool,
}

impl StageDriver for Gate {
    fn talk(
        &mut self,
        seats: &[SeatTurn<'_>],
        _pool: &mut SetPool,
    ) -> Result<Vec<TalkAction>, DriverError> {
        Ok(vec![TalkAction::Silence; seats.len()])
    }

    fn blocks_tail(&self, seat: usize) -> bool {
        self.block_human && seat == 0
    }

    fn vote(&mut self, seats: &[SeatTurn<'_>]) -> Result<Vec<PlayerMask>, DriverError> {
        Ok(vec![PlayerMask(0); seats.len()])
    }

    fn execution(
        &mut self,
        _executed: Option<PlayerId>,
        _alive: PlayerMask,
    ) -> Result<(), DriverError> {
        Ok(())
    }

    fn murder(&mut self, turn: &sim::MurderTurn<'_>) -> Result<PlayerId, DriverError> {
        Ok(Level0::Silent.murder(&MurderCtx {
            query: turn.query,
            executed: turn.executed,
            alive: turn.alive,
        }))
    }

    fn finished(&mut self, _run: &Run) {}
}

#[test]
fn driven_policy_matches_play() {
    let game = six();
    let policy = Level0::BroadcastCell;
    let spec = SeatSpec {
        true_policy: &policy,
        attributed_policy: &policy,
        true_level: 0,
        attributes: 0,
    };
    let seats = [spec, spec, spec];
    let mut pool = SetPool::new();
    let mut draw = ScriptedDraw::new(vec![0; 64]);
    let direct = play(&game, &mut pool, &seats, &mut draw, 8).expect("play");

    let driven_seats: Vec<DrivenSeat> = seats
        .iter()
        .map(|seat| DrivenSeat {
            attributed_policy: seat.attributed_policy,
            tail_policy: seat.true_policy,
            true_level: seat.true_level,
            attributes: seat.attributes,
        })
        .collect();
    let mut driven_pool = SetPool::new();
    let mut driven_draw = ScriptedDraw::new(vec![0; 64]);
    let mut driver = Forward { policy };
    let driven = play_driven(
        &game,
        &mut driven_pool,
        &driven_seats,
        &mut driver,
        &mut driven_draw,
        8,
    )
    .expect("play_driven");
    assert_same(&direct, &driven);
}

#[test]
fn uncommitted_human_blocks_the_tail_until_commit() {
    let game = six();
    let silent = Level0::Silent;
    let stub = StubPolicy;
    let mut seats = Vec::new();
    for index in 0..3 {
        let tail: &dyn sim::Policy = if index == 0 { &stub } else { &silent };
        seats.push(DrivenSeat {
            attributed_policy: &silent,
            tail_policy: tail,
            true_level: 0,
            attributes: 0,
        });
    }
    let mut pool = SetPool::new();
    let mut draw = ScriptedDraw::new(vec![0; 8]);
    let capped = play_driven(
        &game,
        &mut pool,
        &seats,
        &mut Gate { block_human: true },
        &mut draw,
        2,
    )
    .expect("capped play");
    assert!(matches!(capped, Run::Capped(_)), "{capped:?}");

    let mut pool = SetPool::new();
    let mut draw = ScriptedDraw::new(vec![0; 8]);
    let done = play_driven(
        &game,
        &mut pool,
        &seats,
        &mut Gate { block_human: false },
        &mut draw,
        8,
    )
    .expect("committed play");
    let Run::Completed(done) = done else {
        panic!("committed silence should reach a vote");
    };
    assert_eq!(done.votes, vec![PlayerMask(0); 3]);
}

fn assert_same(left: &Run, right: &Run) {
    match (left, right) {
        (Run::Completed(left), Run::Completed(right)) => {
            assert_eq!(left.roster, right.roster);
            assert_eq!(left.prefix, right.prefix);
            assert_eq!(left.round_log, right.round_log);
            assert_eq!(left.votes, right.votes);
            assert_eq!(left.executed, right.executed);
            assert_eq!(left.murdered, right.murdered);
            assert_eq!(left.alive, right.alive);
            assert_eq!(left.score, right.score);
            assert_eq!(left.utilities, right.utilities);
        }
        (Run::Capped(left), Run::Capped(right)) => {
            assert_eq!(left.roster, right.roster);
            assert_eq!(left.prefix, right.prefix);
            assert_eq!(left.silent_run, right.silent_run);
            assert_eq!(left.round_log, right.round_log);
        }
        _ => panic!("runs diverged: {left:?} vs {right:?}"),
    }
}

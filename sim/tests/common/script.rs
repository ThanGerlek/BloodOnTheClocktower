//! A test script lowered into a [`sim::Policy`] and a [`sim::ScriptedDraw`].

use sim::{
    play, PlayError, PlayerId, PlayerMask, Policy, QueryCtx, Run, ScriptedDraw, SeatSpec, SetPool,
    StaticGame, TalkAction,
};

/// One deliberation stage. `speaker` indexes speakers in ascending [`PlayerId`].
#[derive(Clone, Debug)]
pub struct RoundScript {
    pub submissions: Vec<TalkAction>,
    pub speaker: usize,
}

#[derive(Clone, Debug)]
pub struct PlayScript {
    pub roster_index: usize,
    pub rounds: Vec<RoundScript>,
    pub votes: Vec<PlayerMask>,
    pub murder: PlayerId,
}

impl PlayScript {
    /// Roster index, then one speaker index per round in which someone spoke.
    pub fn draw_values(&self) -> Vec<usize> {
        let mut values = vec![self.roster_index];
        for round in &self.rounds {
            let speakers = round
                .submissions
                .iter()
                .filter(|action| matches!(action, TalkAction::Say(_)))
                .count();
            if speakers > 0 {
                values.push(round.speaker);
            }
        }
        values
    }

    pub fn draw(&self) -> ScriptedDraw {
        ScriptedDraw::new(self.draw_values())
    }
}

pub struct ScriptPolicy<'a> {
    pub script: &'a PlayScript,
}

impl Policy for ScriptPolicy<'_> {
    fn talk(&self, ctx: &QueryCtx, _pool: &mut SetPool) -> TalkAction {
        let stage = ctx.view.prefix.0.len() + ctx.view.silent_run as usize;
        self.script
            .rounds
            .get(stage)
            .and_then(|round| round.submissions.get(ctx.me.0 as usize).copied())
            .unwrap_or(TalkAction::Silence)
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        self.script
            .votes
            .get(ctx.me.0 as usize)
            .copied()
            .unwrap_or(PlayerMask(0))
    }

    fn murder(&self, _ctx: &sim::MurderCtx) -> PlayerId {
        self.script.murder
    }
}

pub fn all_silence(player_count: usize, roster_index: usize, murder: PlayerId) -> PlayScript {
    PlayScript {
        roster_index,
        rounds: vec![RoundScript {
            submissions: vec![TalkAction::Silence; player_count],
            speaker: 0,
        }],
        votes: vec![PlayerMask(0); player_count],
        murder,
    }
}

pub fn seats_for<'a>(
    policy: &'a dyn Policy,
    player_count: usize,
    true_level: u32,
    attributes: u32,
) -> Vec<SeatSpec<'a>> {
    (0..player_count)
        .map(|_| SeatSpec {
            true_policy: policy,
            attributed_policy: policy,
            true_level,
            attributes,
        })
        .collect()
}

pub fn run_script(
    game: &StaticGame,
    script: &PlayScript,
    stage_cap: u32,
) -> Result<Run, PlayError> {
    let policy = ScriptPolicy { script };
    let n = game.rosters[script.roster_index.min(game.rosters.len() - 1)]
        .0
        .len();
    let seats = seats_for(&policy, n, 0, 0);
    let mut pool = SetPool::new();
    let mut draw = script.draw();
    play(game, &mut pool, &seats, &mut draw, stage_cap)
}

/// Policy of function pointers, so the same functions serve every borrow of a context.
pub struct FnPolicy {
    pub talk_fn: fn(&QueryCtx, &mut SetPool) -> TalkAction,
    pub vote_fn: fn(&QueryCtx) -> PlayerMask,
    pub murder_fn: fn(&sim::MurderCtx) -> PlayerId,
}

impl Policy for FnPolicy {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        (self.talk_fn)(ctx, pool)
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        (self.vote_fn)(ctx)
    }

    fn murder(&self, ctx: &sim::MurderCtx) -> PlayerId {
        (self.murder_fn)(ctx)
    }
}

pub fn silent_talk(_ctx: &QueryCtx, _pool: &mut SetPool) -> TalkAction {
    TalkAction::Silence
}

pub fn empty_vote(_ctx: &QueryCtx) -> PlayerMask {
    PlayerMask(0)
}

pub fn murder_seat0(_ctx: &sim::MurderCtx) -> PlayerId {
    PlayerId(0)
}

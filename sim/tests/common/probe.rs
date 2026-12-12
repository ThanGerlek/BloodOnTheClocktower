//! Records the contexts a policy is shown.

use std::cell::RefCell;

use sim::{
    CellId, MurderCtx, PlayerId, PlayerMask, Policy, QueryCtx, SetPool, TalkAction, WorkingView,
};

#[derive(Clone, Debug)]
pub struct TalkSeen {
    pub me: PlayerId,
    pub cell: CellId,
    pub prefix_len: usize,
    pub silent_run: u32,
    pub tail_established: bool,
    pub action: TalkAction,
}

#[derive(Clone, Debug)]
pub struct VoteSeen {
    pub me: PlayerId,
    pub cell: CellId,
    pub tail_established: bool,
    pub ballot: PlayerMask,
}

#[derive(Clone, Debug)]
pub struct MurderSeen {
    pub me: PlayerId,
    pub cell: CellId,
    pub executed: Option<PlayerId>,
    pub alive: PlayerMask,
    pub target: PlayerId,
}

#[derive(Clone, Debug)]
pub enum ProbeEvent {
    Talk(TalkSeen),
    Vote(VoteSeen),
    Murder(MurderSeen),
}

pub struct RecordingPolicy<P> {
    inner: P,
    log: RefCell<Vec<ProbeEvent>>,
}

impl<P> RecordingPolicy<P> {
    pub fn new(inner: P) -> Self {
        Self {
            inner,
            log: RefCell::new(Vec::new()),
        }
    }

    pub fn events(&self) -> Vec<ProbeEvent> {
        self.log.borrow().clone()
    }
}

impl<P: Policy> Policy for RecordingPolicy<P> {
    fn talk(&self, ctx: &QueryCtx, pool: &mut SetPool) -> TalkAction {
        let action = self.inner.talk(ctx, pool);
        self.log.borrow_mut().push(ProbeEvent::Talk(TalkSeen {
            me: ctx.me,
            cell: ctx.cell,
            prefix_len: ctx.view.prefix.0.len(),
            silent_run: ctx.view.silent_run,
            tail_established: ctx.view.tail_established,
            action,
        }));
        action
    }

    fn vote(&self, ctx: &QueryCtx) -> PlayerMask {
        let ballot = self.inner.vote(ctx);
        self.log.borrow_mut().push(ProbeEvent::Vote(VoteSeen {
            me: ctx.me,
            cell: ctx.cell,
            tail_established: ctx.view.tail_established,
            ballot,
        }));
        ballot
    }

    fn murder(&self, ctx: &MurderCtx) -> PlayerId {
        let target = self.inner.murder(ctx);
        self.log.borrow_mut().push(ProbeEvent::Murder(MurderSeen {
            me: ctx.query.me,
            cell: ctx.query.cell,
            executed: ctx.executed,
            alive: ctx.alive,
            target,
        }));
        target
    }
}

pub fn view_snapshot(view: &WorkingView) -> (usize, u32, bool) {
    (view.prefix.0.len(), view.silent_run, view.tail_established)
}

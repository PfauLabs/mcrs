use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_transaction::MAX_OPS;
use mcrs_minecraft_inventory_transaction::Op;

use crate::RequestId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestKind {
    Action,
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    id: RequestId,
    kind: RequestKind,
    ops: [Option<Op<SlotRef, Entity>>; MAX_OPS],
    len: usize,
}

impl Request {
    #[must_use]
    pub fn new(id: RequestId) -> Self {
        Self::of_kind(id, RequestKind::Action)
    }

    #[must_use]
    pub fn close(id: RequestId) -> Self {
        Self::of_kind(id, RequestKind::Close)
    }

    fn of_kind(id: RequestId, kind: RequestKind) -> Self {
        Self {
            id,
            kind,
            ops: [None; MAX_OPS],
            len: 0,
        }
    }

    #[must_use]
    pub fn id(&self) -> RequestId {
        self.id
    }

    #[must_use]
    pub fn kind(&self) -> RequestKind {
        self.kind
    }

    pub fn ops(&self) -> impl Iterator<Item = Op<SlotRef, Entity>> + '_ {
        let past_max = (self.ops.last().copied().flatten()).filter(|_| self.len > MAX_OPS);
        self.ops.iter().flatten().copied().chain(past_max)
    }

    #[must_use]
    pub fn with(mut self, op: Op<SlotRef, Entity>) -> Self {
        if let Some(free) = self.ops.get_mut(self.len) {
            *free = Some(op);
        }
        self.len = self.len.saturating_add(1);
        self
    }
}

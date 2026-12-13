use crate::{ClickError, Menu, Operations, Slots};
use mcrs_minecraft_inventory_transaction::{Filter, Op, Planned};

pub(crate) struct View<'a, M, S> {
    pub(crate) menu: &'a M,
    pub(crate) slots: &'a S,
}

pub(crate) type Seat<S> = Seen<<S as Slots>::Slot, <S as Slots>::Stack>;
pub(crate) type Ops<S> = Operations<<S as Slots>::Slot, <S as Slots>::Stack>;
pub(crate) type Operation<S> = Op<<S as Slots>::Slot, Planned<<S as Slots>::Stack>>;

impl<M: Menu<Slot = S::Slot>, S: Slots> View<'_, M, S> {
    pub(crate) fn load(&self, slot: S::Slot) -> Result<Seat<S>, ClickError> {
        let loaded = self.slots.load(slot).ok_or(ClickError::NoSuchSlot)?;
        Ok(Seen {
            slot,
            stack: loaded.stack.filter(|stack| stack.count > 0),
            limit: loaded.limit,
            take: loaded.take,
        })
    }

    pub(crate) fn entry(&self, index: u16) -> Result<Seat<S>, ClickError> {
        let slot = self.menu.slot(index).ok_or(ClickError::NoSuchEntry)?;
        self.load(slot).map_err(|_| ClickError::NoSuchEntry)
    }

    pub(crate) fn cursor(&self) -> Result<Seat<S>, ClickError> {
        self.load(self.slots.cursor())
    }

    pub(crate) fn same(&self, left: Planned<S::Stack>, right: Planned<S::Stack>) -> bool {
        left.kind == right.kind && self.slots.equal(left.stack, right.stack)
    }

    pub(crate) fn place(&self, slot: &Seat<S>, stack: Planned<S::Stack>) -> bool {
        self.slots.place(slot.slot, stack.stack) == Filter::Permits
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen<I, T> {
    pub(crate) slot: I,
    pub(crate) stack: Option<Planned<T>>,
    pub(crate) limit: u8,
    pub(crate) take: Filter,
}

impl<I, T> Seen<I, T> {
    pub(crate) fn cap(&self, stack: Planned<T>) -> u8 {
        self.limit.min(stack.max)
    }

    pub(crate) fn takes(&self) -> bool {
        self.take == Filter::Permits
    }
}

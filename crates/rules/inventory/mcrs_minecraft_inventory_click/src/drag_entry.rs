use crate::view::{Seat, View};
use crate::{Menu, Slots};
use mcrs_minecraft_inventory_drag::DragEntry;
use mcrs_minecraft_inventory_transaction::Planned;

#[must_use]
pub fn stays_in_drag<M, S>(menu: &M, slots: &S, index: u16) -> Option<DragEntry>
where
    M: Menu<Slot = S::Slot>,
    S: Slots,
{
    at_cursor(menu, slots, index, drag_entry)
}

fn at_cursor<M, S>(
    menu: &M,
    slots: &S,
    index: u16,
    entry: impl FnOnce(&View<'_, M, S>, u16, &Seat<S>, Planned<S::Stack>) -> Option<DragEntry>,
) -> Option<DragEntry>
where
    M: Menu<Slot = S::Slot>,
    S: Slots,
{
    let view = View { menu, slots };
    let carried = view.cursor().ok()?.stack?;
    let target = view.entry(index).ok()?;
    entry(&view, index, &target, carried)
}

pub(crate) fn drag_entry<M, S>(
    view: &View<'_, M, S>,
    index: u16,
    target: &Seat<S>,
    carried: Planned<S::Stack>,
) -> Option<DragEntry>
where
    M: Menu<Slot = S::Slot>,
    S: Slots,
{
    if !holds(view, target, carried) || !view.menu.permits_drag(index) {
        return None;
    }
    Some(DragEntry {
        held: target.stack.map_or(0, |held| held.count),
        cap: target.cap(carried),
    })
}

fn holds<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    target: &Seat<S>,
    carried: Planned<S::Stack>,
) -> bool {
    match target.stack {
        None => true,
        Some(held) => view.same(held, carried) && held.count <= carried.max,
    }
}

#[must_use]
pub fn joins_drag<M, S>(menu: &M, slots: &S, index: u16) -> Option<DragEntry>
where
    M: Menu<Slot = S::Slot>,
    S: Slots,
{
    at_cursor(menu, slots, index, joins)
}

pub(crate) fn joins<M, S>(
    view: &View<'_, M, S>,
    index: u16,
    target: &Seat<S>,
    carried: Planned<S::Stack>,
) -> Option<DragEntry>
where
    M: Menu<Slot = S::Slot>,
    S: Slots,
{
    let entry = drag_entry(view, index, target, carried)?;
    (view.menu.is_button(index) || view.place(target, carried)).then_some(entry)
}

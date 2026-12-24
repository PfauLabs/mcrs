use crate::pick_up::{MouseButton, drop_cursor};
use crate::view::{Ops, Seat, Seen, View};
use crate::{
    ClickError, ClickPlayer, Menu, Operations, PlannedClick, Slots, drag_click, pick_up, swap,
};
use mcrs_minecraft_container_click::{Click, ClickKind, Clicked};
use mcrs_minecraft_inventory_drag::Drag;
use mcrs_minecraft_inventory_player::PlayerMode;
use mcrs_minecraft_inventory_transaction::{Op, Planned};

pub fn request<M, S>(
    click: Click,
    player: ClickPlayer,
    menu: &M,
    slots: &S,
    drag: &mut Drag,
    ops: &mut Operations<S::Slot, S::Stack>,
) -> Result<PlannedClick, ClickError>
where
    M: Menu<Slot = S::Slot>,
    S: Slots,
{
    ops.clear();
    if let Clicked::Entry(index) = click.clicked
        && index >= menu.entry_count()
    {
        return Err(ClickError::NoSuchEntry);
    }
    let view = View { menu, slots };
    let planned = plan(&view, click, player, drag, ops);
    if planned.is_err() {
        ops.clear();
    }
    planned
}

fn plan<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    click: Click,
    player: ClickPlayer,
    drag: &mut Drag,
    ops: &mut Ops<S>,
) -> Result<PlannedClick, ClickError> {
    match click.kind {
        ClickKind::Drag => return drag_click::drag_click(view, click, player, drag, ops),
        _ if drag.kind().is_some() => drag.reset(),
        _ if let Clicked::Entry(entry) = click.clicked
            && view.menu.is_button(entry) =>
        {
            return Ok(match click.entry_press() {
                Some(press) => PlannedClick::Press { entry, press },
                None => PlannedClick::Operations,
            });
        }
        ClickKind::PickUp => pick_up::pick_up(view, click, ops)?,
        ClickKind::QuickMove => quick_move(view, click, ops)?,
        ClickKind::Swap => swap::swap(view, click, player, ops)?,
        ClickKind::Clone => clone(view, click, player, ops)?,
        ClickKind::Throw => throw(view, click, ops)?,
        ClickKind::PickUpAll => pick_up_all(view, click, ops)?,
    }
    Ok(PlannedClick::Operations)
}

fn clone<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    click: Click,
    player: ClickPlayer,
    ops: &mut Ops<S>,
) -> Result<(), ClickError> {
    let Clicked::Entry(index) = click.clicked else {
        return Ok(());
    };
    if player.mode != PlayerMode::Creative {
        return Ok(());
    }
    let cursor = view.cursor()?;
    if cursor.stack.is_some() {
        return Ok(());
    }
    let Some(held) = view.entry(index)?.stack else {
        return Ok(());
    };
    ops.push(Op::Set {
        slot: cursor.slot,
        stack: Some(Planned {
            count: held.max,
            ..held
        }),
        count: held.max,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    First,
    Second,
}

fn pick_up_all<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    click: Click,
    ops: &mut Ops<S>,
) -> Result<(), ClickError> {
    let Clicked::Entry(index) = click.clicked else {
        return Ok(());
    };
    let cursor = view.cursor()?;
    let Some(carried) = cursor.stack else {
        return Ok(());
    };
    let clicked = view.entry(index)?;
    if clicked.stack.is_some() && clicked.takes() {
        return Ok(());
    }
    let entries = view.menu.entry_count();
    let mut count = carried.count;
    for visit in [Visit::First, Visit::Second] {
        for position in 0..entries {
            if count >= carried.max {
                return Ok(());
            }
            let entry = match click.button {
                0 => position,
                _ => entries - 1 - position,
            };
            if !view.menu.permits_pick_up_all(entry) {
                continue;
            }
            let source = view.entry(entry)?;
            let Some(held) = source.stack else {
                continue;
            };
            let left = held.count.saturating_sub(ops.split_from(source.slot));
            if left == 0
                || left > carried.max
                || !view.same(held, carried)
                || !source.takes()
                || (visit == Visit::First && left == held.max)
            {
                continue;
            }
            let taken = left.min(carried.max - count);
            if taken < left && !view.place(&source, held) {
                continue;
            }
            ops.push(Op::Split {
                from: source.slot,
                to: cursor.slot,
                count: taken,
            })?;
            count += taken;
        }
    }
    Ok(())
}

fn quick_move<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    click: Click,
    ops: &mut Ops<S>,
) -> Result<(), ClickError> {
    let Some(button) = MouseButton::from_button(click.button) else {
        return Ok(());
    };
    let index = match click.clicked {
        Clicked::Outside => return drop_cursor(view, button, ops),
        Clicked::Nowhere => return Ok(()),
        Clicked::Entry(index) => index,
    };
    let source = view.entry(index)?;
    let Some(moving) = source.stack else {
        return Ok(());
    };
    if !source.takes() {
        return Ok(());
    }
    let mut left = moving.count;
    while left > 0 {
        let start = ops.clone();
        let remaining = Planned {
            count: left,
            ..moving
        };
        let moved = pass(view, index, &source, remaining, &start, ops)?;
        if moved == 0 {
            break;
        }
        left = left.saturating_sub(moved);
    }
    Ok(())
}

fn pass<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    index: u16,
    source: &Seat<S>,
    moving: Planned<S::Stack>,
    start: &Ops<S>,
    ops: &mut Ops<S>,
) -> Result<u8, ClickError> {
    let holds_empty = |entry: u16| {
        let seat = view.entry(entry).ok();
        seat.is_some_and(|seat| held_at_start(&seat, moving, start).is_none())
    };
    let mut left = moving.count;
    if view.slots.can_stack(moving) {
        for destination in view.menu.quick_move_destinations(index, &holds_empty) {
            if left == 0 {
                break;
            }
            let target = view.entry(destination)?;
            let Some(held) = held_at_start(&target, moving, start) else {
                continue;
            };
            if !view.same(moving, held) || !view.place(&target, moving) {
                continue;
            }
            let count = left.min(target.cap(held).saturating_sub(held.count));
            if count > 0 {
                ops.push(Op::Split {
                    from: source.slot,
                    to: target.slot,
                    count,
                })?;
                left -= count;
            }
        }
    }
    if left == 0 {
        return Ok(moving.count);
    }
    for destination in view.menu.quick_move_destinations(index, &holds_empty) {
        let target = view.entry(destination)?;
        if held_at_start(&target, moving, start).is_some() || !view.place(&target, moving) {
            continue;
        }
        let count = left.min(target.cap(moving));
        ops.push(Op::Split {
            from: source.slot,
            to: target.slot,
            count,
        })?;
        left -= count;
        break;
    }
    Ok(moving.count.saturating_sub(left))
}

fn held_at_start<I: Copy + PartialEq, T: Copy>(
    seat: &Seen<I, T>,
    moving: Planned<T>,
    start: &Operations<I, T>,
) -> Option<Planned<T>> {
    let given = start.split_to(seat.slot);
    match seat.stack {
        Some(stack) => Some(Planned {
            count: stack.count.saturating_add(given),
            ..stack
        }),
        None if given > 0 => Some(Planned {
            count: given,
            ..moving
        }),
        None => None,
    }
}

fn throw<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    click: Click,
    ops: &mut Ops<S>,
) -> Result<(), ClickError> {
    let Clicked::Entry(index) = click.clicked else {
        return Ok(());
    };
    if view.cursor()?.stack.is_some() {
        return Ok(());
    }
    let source = view.entry(index)?;
    let Some(held) = source.stack else {
        return Ok(());
    };
    if !source.takes() {
        return Ok(());
    }
    let count = match click.button {
        0 => 1,
        _ => held.count,
    };
    ops.push(Op::Drop {
        from: source.slot,
        count,
    })
}

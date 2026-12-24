use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_inventory_player::HOTBAR;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_inventory_player::Slot;
use mcrs_minecraft_inventory_player::Stacking;
use mcrs_minecraft_inventory_player::insert;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_inventory_transaction::Planned;

use crate::ClickError;
use crate::ClickPlayer;
use crate::Menu;
use crate::Slots;
use crate::view::Ops;
use crate::view::Seat;
use crate::view::View;

pub(crate) fn swap<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    click: Click,
    player: ClickPlayer,
    ops: &mut Ops<S>,
) -> Result<(), ClickError> {
    let Clicked::Entry(index) = click.clicked else {
        return Ok(());
    };
    let Some(key) = swap_button_slot(click.button) else {
        return Ok(());
    };
    let hotbar = view.slots.inventory(key).ok_or(ClickError::NoSuchSlot)?;
    let hotbar = view.load(hotbar)?;
    let target = view.entry(index)?;
    if target.slot == hotbar.slot {
        return Ok(());
    }
    let exchange = |left: &Seat<S>, right: &Seat<S>| Op::Swap {
        left: left.slot,
        right: right.slot,
    };
    let returns = |held: Planned<S::Stack>| held.count <= hotbar.limit && view.place(&hotbar, held);
    match (target.stack, hotbar.stack) {
        (None, None) => Ok(()),
        (_, Some(_)) if !hotbar.takes() => Ok(()),
        (Some(held), None) if !returns(held) => Ok(()),
        (Some(_), None) if target.takes() => ops.push(exchange(&target, &hotbar)),
        (Some(_), None) => Ok(()),
        (None, Some(keyed)) if !view.place(&target, keyed) => Ok(()),
        (None, Some(keyed)) if keyed.count <= target.cap(keyed) => {
            ops.push(exchange(&hotbar, &target))
        }
        (None, Some(keyed)) => fill::<S>(&target, &hotbar, target.cap(keyed), 0, ops),
        (Some(_), Some(keyed)) if !target.takes() || !view.place(&target, keyed) => Ok(()),
        (Some(held), Some(keyed)) if keyed.count <= target.cap(keyed) => {
            if returns(held) {
                ops.push(exchange(&target, &hotbar))
            } else {
                Ok(())
            }
        }
        (Some(held), Some(keyed)) => {
            let filled = target.cap(keyed);
            let left = Seat::<S> {
                stack: Some(Planned {
                    count: keyed.count - filled,
                    ..keyed
                }),
                ..hotbar
            };
            let returned = insert_held(view, &target, &left, held, player.selected, ops)?;
            fill::<S>(&target, &hotbar, filled, returned, ops)
        }
    }
}

fn fill<S: Slots>(
    target: &Seat<S>,
    hotbar: &Seat<S>,
    filled: u8,
    returned: u8,
    ops: &mut Ops<S>,
) -> Result<(), ClickError> {
    let (from, to) = if filled >= returned {
        (hotbar.slot, target.slot)
    } else {
        (target.slot, hotbar.slot)
    };
    match filled.abs_diff(returned) {
        0 => Ok(()),
        count => ops.push(Op::Split { from, to, count }),
    }
}

fn insert_held<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    target: &Seat<S>,
    hotbar: &Seat<S>,
    held: Planned<S::Stack>,
    selected: u8,
    ops: &mut Ops<S>,
) -> Result<u8, ClickError> {
    let mut pushed: Result<(), ClickError> = Ok(());
    let mut returned = 0;
    let slot = |index: u16| {
        let Some(slot) = view.slots.inventory(index) else {
            return Slot::Other;
        };
        if slot == target.slot {
            return Slot::Other;
        }
        let seen = if slot == hotbar.slot {
            *hotbar
        } else {
            let Ok(seen) = view.load(slot) else {
                return Slot::Other;
            };
            seen
        };
        if !view.place(&seen, held) {
            return Slot::Other;
        }
        match seen.stack {
            None => Slot::Empty,
            Some(stack) if view.same(stack, held) && view.slots.can_stack(stack) => {
                match seen.cap(stack).checked_sub(stack.count) {
                    Some(room) if room > 0 => Slot::Alike { room },
                    _ => Slot::Other,
                }
            }
            Some(_) => Slot::Other,
        }
    };
    let merge = |index: u16, count: u8| {
        if pushed.is_err() {
            return;
        }
        pushed = match view.slots.inventory(index) {
            Some(to) if to == hotbar.slot => {
                returned = count;
                Ok(())
            }
            Some(to) => ops.push(Op::Split {
                from: target.slot,
                to,
                count,
            }),
            None => Err(ClickError::NoSuchSlot),
        };
    };
    let stacking = if view.slots.can_stack(held) {
        Stacking::Stacks
    } else {
        Stacking::Alone
    };
    let insertion = insert(held.count, held.max, stacking, selected, slot, merge);
    pushed?;
    if let Some(empty) = insertion.empty
        && insertion.filled > 0
    {
        let to = view.slots.inventory(empty).ok_or(ClickError::NoSuchSlot)?;
        ops.push(Op::Split {
            from: target.slot,
            to,
            count: insertion.filled,
        })?;
    }
    if insertion.rest > 0 {
        ops.push(Op::Drop {
            from: target.slot,
            count: insertion.rest,
        })?;
    }
    Ok(returned)
}

fn swap_button_slot(button: u8) -> Option<u16> {
    let slot = u16::from(button);
    (HOTBAR.contains(&slot) || slot == OFF_HAND).then_some(slot)
}

use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::Budget;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, MALFORMED, Part, Remaps, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};
use mcrs_minecraft_resource::ResourceLocation;

use crate::state::State;

const STONE: &str = "minecraft:stone";
const CLICK_SLOT_LEN: usize = 3;
const SLOT_LEN: usize = 2;
const NO_CHECKSUM: u8 = 0;
const NO_ENTRIES: (VarInt, VarInt) = (VarInt(0), VarInt(0));

#[derive(Clone, Copy, PartialEq, Eq)]
enum Claim {
    Empty,
    Plain { item: i32, count: i32 },
    NeverMatching { item: i32 },
}

pub(crate) fn signed_chat(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    c.out.edit(target, frame.body, |e| {
        let rest = e.rest();
        e.bytes(rest.len())?;
        let end = e.here();
        e.insert(&end, &NO_CHECKSUM)
    })?;
    Ok(Handled::Done)
}

pub(crate) fn container_click(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let remaps = &c.hop.up;
    let resynced = &mut c.session.counters.resynced;
    let state = &mut *c.state;
    c.out
        .edit(target, frame.body, |e| {
            let container = e.read::<VarInt>()?.value().0;
            e.read::<VarInt>()?;
            e.bytes(CLICK_SLOT_LEN)?;
            e.read::<VarInt>()?;
            for _ in 0..*e.length()?.value() {
                e.bytes(SLOT_LEN)?;
                let (stack, claim) = stack(remaps, e)?;
                write(e, &stack, claim, resynced)?;
            }
            let (stack, claim) = stack(remaps, e)?;
            if !e.rest().is_empty() {
                return Err(MALFORMED);
            }
            let uncertain = state.uncertain_cursor == Some(container);
            let claim = match (uncertain, claim) {
                (false, claim) => claim,
                (true, Claim::Empty) => Claim::NeverMatching {
                    item: stone(remaps)?,
                },
                (true, Claim::Plain { item, .. } | Claim::NeverMatching { item }) => {
                    Claim::NeverMatching { item }
                }
            };
            if matches!(claim, Claim::NeverMatching { .. }) {
                state.uncertain_cursor = Some(container);
            }
            write(e, &stack, claim, resynced)
        })
        .map(|()| Handled::Done)
}

pub(crate) fn container_close(
    c: &mut Ctx<'_, State>,
    _: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.state.uncertain_cursor = None;
    Ok(Handled::Unchanged)
}

fn stone(remaps: &Remaps) -> Result<i32, TranslateError> {
    remaps
        .to
        .items
        .and_then(|order| order.id_of(ResourceLocation::split_unchecked(STONE)))
        .and_then(|id| i32::try_from(id).ok())
        .ok_or(TranslateError::Internal)
}

fn stack<'a>(
    remaps: &Remaps,
    e: &mut Editor<'a, '_>,
) -> Result<(Part<'a, ()>, Claim), TranslateError> {
    let mut rest = e.rest();
    let mut patched = 0u32;
    let mut removed = 0u32;
    let head = scan_wire(
        &remaps.from.stacks,
        &mut rest,
        &mut |_, _| patched = patched.saturating_add(1),
        &mut |_| removed = removed.saturating_add(1),
        &mut Budget::default(),
    )
    .map_err(TranslateError::from)?;
    let stack = e.read_to(rest)?;
    if head.count <= 0 {
        return Ok((stack, Claim::Empty));
    }
    let item = u32::try_from(head.item).map_err(|_| MALFORMED)?;
    let item = match remaps.item.get(item) {
        Some(item) => i32::try_from(item).map_err(|_| TranslateError::Internal)?,
        None => {
            return Ok((
                stack,
                Claim::NeverMatching {
                    item: stone(remaps)?,
                },
            ));
        }
    };
    let claim = if patched == 0 && removed == 0 {
        Claim::Plain {
            item,
            count: head.count,
        }
    } else {
        Claim::NeverMatching { item }
    };
    Ok((stack, claim))
}

fn write<'a>(
    e: &mut Editor<'a, '_>,
    stack: &Part<'a, ()>,
    claim: Claim,
    resynced: &mut u64,
) -> Result<(), TranslateError> {
    match claim {
        Claim::Empty => e.replace(stack, &false),
        Claim::Plain { item, count } => {
            e.replace(stack, &(true, VarInt(item), VarInt(count), NO_ENTRIES))
        }
        Claim::NeverMatching { item } => {
            *resynced = resynced.saturating_add(1);
            e.replace(stack, &(true, VarInt(item), VarInt(0), NO_ENTRIES))
        }
    }
}

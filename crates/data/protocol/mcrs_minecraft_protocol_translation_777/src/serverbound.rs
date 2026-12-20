use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::ServerboundSelectKnownPacks;
use mcrs_minecraft_protocol_serverbound::action_id::{
    STAB_777, STAB_778, SWAP_ITEM_WITH_OFFHAND_777, SWAP_ITEM_WITH_OFFHAND_778,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation_rules::Handled;

use crate::stack;
use crate::state::State;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::{Counters, Editor, Edits, Frame, Records};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::{CreativeTarget, Stacks, creative_slot};
use mcrs_minecraft_protocol_translation_rules::{entry_count, hashed_extent, map_claim_with};

const UNSAFE_VALUES: [u16; 2] = [
    DataComponentType::Consumable.id().number(),
    DataComponentType::Equippable.id().number(),
];

const PRESENT: u8 = 1;

pub(crate) fn no_known_packs(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    known_packs(&mut c.session.edits, frame.body, &mut c.out).map(|()| Handled::Done)
}

pub(crate) fn player_action(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    swap_action(&mut c.session.edits, frame.body, &mut c.out)
}

pub(crate) fn creative_slot_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut discarded = 0u64;
    let mut stacks = Stacks::new(&c.hop.up, &[], &mut discarded);
    creative_slot(
        &mut stacks,
        &mut c.session.edits,
        &mut c.session.scratch,
        CreativeTarget {
            packet: serverbound_v778::play_serverbound::SET_CREATIVE_MODE_SLOT,
            shapes: &SHAPES,
        },
        frame.body,
        &mut c.out,
        stack::up,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn container_click_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let remaps = &c.hop.up;
    let counters = &mut c.session.counters;
    c.out
        .edit(
            &mut c.session.edits,
            serverbound_v778::play_serverbound::CONTAINER_CLICK,
            frame.body,
            |e| container_click(remaps, counters, e),
        )
        .map(|()| Handled::Done)
}

fn known_packs(
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    ServerboundSelectKnownPacks::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    out.edit(
        edits,
        serverbound_v778::configuration_serverbound::SELECT_KNOWN_PACKS,
        &[],
        |e| e.insert(&e.here(), &VarInt(0)),
    )
}

fn swap_action(
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let action = match VarInt::decode(&mut &*body).map_err(|_| MALFORMED)?.0 {
        0..SWAP_ITEM_WITH_OFFHAND_777 => return Ok(Handled::Pass),
        SWAP_ITEM_WITH_OFFHAND_777 => SWAP_ITEM_WITH_OFFHAND_778,
        STAB_777 => STAB_778,
        _ => return Err(MALFORMED),
    };
    out.edit(
        edits,
        serverbound_v778::play_serverbound::PLAYER_ACTION,
        body,
        |e| {
            let read = e.read::<VarInt>()?;
            e.replace(&read, &VarInt(action))
        },
    )?;
    Ok(Handled::Done)
}

fn container_click(
    remaps: &Remaps,
    counters: &mut Counters,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    e.read::<VarInt>()?;
    e.bytes(3)?;
    e.read::<VarInt>()?;
    let changed = e.read::<VarInt>()?.value().0;
    if changed < 0 {
        return Err(MALFORMED);
    }
    for _ in 0..changed {
        e.bytes(2)?;
        hashed_claim(counters, remaps, e)?;
    }
    hashed_claim(counters, remaps, e)
}

fn hashed_claim(
    counters: &mut Counters,
    remaps: &Remaps,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    if u8::decode(&mut rest).map_err(|_| MALFORMED)? != PRESENT {
        return map_claim_with(e, remaps, |id| remaps.data_component_type.wire(id));
    }
    let claim = hashed_extent(&mut rest)?;
    if !has_unsafe_value(remaps, claim)? {
        return map_claim_with(e, remaps, |id| remaps.data_component_type.wire(id));
    }
    e.bytes(1)?;
    let field = e.read_to(rest)?;
    let never = VarInt(never_match_item(remaps, claim)?);
    e.replace(&field, &(never, VarInt(0), VarInt(0), VarInt(0)))?;
    counters.resynced = counters.resynced.saturating_add(1);
    Ok(())
}

fn never_match_item(remaps: &Remaps, mut claim: &[u8]) -> Result<i32, TranslateError> {
    let item = u32::try_from(VarInt::decode(&mut claim)?.0).map_err(|_| MALFORMED)?;
    let native = remaps.item.map(item)?;
    i32::try_from(native).map_err(|_| TranslateError::Internal)
}

fn has_unsafe_value(remaps: &Remaps, mut claim: &[u8]) -> Result<bool, TranslateError> {
    VarInt::decode(&mut claim)?.0;
    VarInt::decode(&mut claim)?.0;
    for _ in 0..entry_count(&mut claim)? {
        let component = u32::try_from(VarInt::decode(&mut claim)?.0).ok();
        <[u8; 4]>::decode(&mut claim).map_err(|_| MALFORMED)?;
        let native = component.and_then(|component| remaps.data_component_type.get(component));
        if UNSAFE_VALUES
            .iter()
            .any(|unsafe_type| Some(u32::from(*unsafe_type)) == native)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

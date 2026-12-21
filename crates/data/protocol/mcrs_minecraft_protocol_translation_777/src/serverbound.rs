use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_serverbound::action_id::{
    STAB_777, STAB_778, SWAP_ITEM_WITH_OFFHAND_777, SWAP_ITEM_WITH_OFFHAND_778,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation_rules::Handled;

use crate::stack;
use crate::state::State;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::{Edits, Frame, Records};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::{Stacks, creative_slot};
use mcrs_minecraft_protocol_translation_rules::{container_click_with, entry_count};

const UNSAFE_VALUES: [u16; 2] = [
    DataComponentType::Consumable.id().number(),
    DataComponentType::Equippable.id().number(),
];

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
        &stack::RULES,
        &mut stacks,
        &mut c.session.edits,
        &mut c.session.scratch,
        serverbound_v778::play_serverbound::SET_CREATIVE_MODE_SLOT,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn container_click_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    container_click_with(c, frame, has_unsafe_value, |remaps, id| {
        remaps.data_component_type.wire(id)
    })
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

fn has_unsafe_value(remaps: &Remaps, mut claim: &[u8]) -> Result<bool, TranslateError> {
    VarInt::decode(&mut claim)?;
    VarInt::decode(&mut claim)?;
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

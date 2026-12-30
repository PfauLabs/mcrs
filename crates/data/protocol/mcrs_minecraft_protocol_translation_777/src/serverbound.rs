use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_serverbound::action_id::{
    STAB_777, STAB_778, SWAP_ITEM_WITH_OFFHAND_777, SWAP_ITEM_WITH_OFFHAND_778,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation_rules::Handled;

use crate::state::State;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::{Frame, Records};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::{
    can_hold_unsafe_value, container_click_with, entry_count,
};

pub(crate) fn player_action(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    swap_action(frame.body, &mut c.out)
}

pub(crate) fn container_click_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    container_click_with(c, frame, has_unsafe_value, |remaps, id| {
        remaps.data_component_type.wire(id)
    })
}

fn swap_action(body: &[u8], out: &mut Records<'_>) -> Result<Handled, TranslateError> {
    let action = match VarInt::decode(&mut &*body).map_err(|_| MALFORMED)?.0 {
        0..SWAP_ITEM_WITH_OFFHAND_777 => return Ok(Handled::Pass),
        SWAP_ITEM_WITH_OFFHAND_777 => SWAP_ITEM_WITH_OFFHAND_778,
        STAB_777 => STAB_778,
        _ => return Err(MALFORMED),
    };
    out.edit(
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
        let key = component.and_then(|component| remaps.from.data_component_types.key(component));
        if key.is_some_and(|key| {
            matches!(
                key,
                DataComponentType::Consumable | DataComponentType::Equippable
            ) || can_hold_unsafe_value(key)
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape_codec::{list_tag_members, listed_nbt, listed_value};
use mcrs_minecraft_protocol::{Decode, Encode};
use mcrs_minecraft_text::RawText;
use tracing::warn;

pub(crate) fn list_payload(
    payload: &mut PacketPayload,
    names: &impl NameLookup,
    buffer: &mut Vec<u8>,
) {
    let mut list = |text: &mut RawText<'static>| list_raw_text(text, names, buffer);
    match payload {
        PacketPayload::SystemChat(packet) => list(&mut packet.content),
        PacketPayload::DisguisedChat(packet) => {
            list(&mut packet.message);
            list(&mut packet.sender_name);
            packet.target_name.iter_mut().for_each(&mut list);
        }
        PacketPayload::PlayerChat(chat) => {
            chat.unsigned_content.iter_mut().for_each(&mut list);
            list(&mut chat.sender_name);
            chat.target_name.iter_mut().for_each(&mut list);
        }
        PacketPayload::PlayerCombatKill(packet) => list(&mut packet.message),
        PacketPayload::Disconnect { reason, .. } => {
            if let Some(listed) = listed_value(reason, names) {
                *reason = listed;
            }
        }
        PacketPayload::OpenScreen(packet) => list(&mut packet.title),
        PacketPayload::TabList(packet) => {
            list(&mut packet.header);
            list(&mut packet.footer);
        }
        PacketPayload::CommandSuggestions(packet) => {
            for suggestion in &mut packet.suggestions {
                suggestion.tooltip.iter_mut().for_each(&mut list);
            }
        }
        PacketPayload::BlockEntityData(packet) => {
            if let Some((_, data)) = &mut packet.data {
                list_tag_members(data, names);
            }
        }
        _ => {}
    }
}

fn list_raw_text(raw: &mut RawText<'static>, names: &impl NameLookup, buffer: &mut Vec<u8>) {
    let Some(listed) = listed_nbt(raw.as_bytes(), names) else {
        return;
    };
    buffer.clear();
    let listed = listed
        .encode(&mut *buffer)
        .and_then(|()| RawText::decode(&mut buffer.as_slice()));
    match listed {
        Ok(listed) => raw.copy_from(&listed),
        Err(error) => warn!("the tags of a text stay named: {error}"),
    }
}

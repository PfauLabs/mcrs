use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape_codec::listed_text;
use mcrs_minecraft_text::RawText;
use tracing::warn;

pub(crate) fn list_payload(payload: &mut PacketPayload, names: &impl NameLookup) {
    let list = |text: &mut RawText<'static>| list_raw_text(text, names);
    match payload {
        PacketPayload::SystemChat(packet) => list(&mut packet.content),
        PacketPayload::DisguisedChat(packet) => {
            list(&mut packet.message);
            list(&mut packet.sender_name);
            packet.target_name.iter_mut().for_each(list);
        }
        PacketPayload::PlayerChat(chat) => {
            chat.unsigned_content.iter_mut().for_each(list);
            list(&mut chat.sender_name);
            chat.target_name.iter_mut().for_each(list);
        }
        PacketPayload::PlayerCombatKill(packet) => list(&mut packet.message),
        PacketPayload::OpenScreen(packet) => list(&mut packet.title),
        PacketPayload::TabList(packet) => {
            list(&mut packet.header);
            list(&mut packet.footer);
        }
        PacketPayload::CommandSuggestions(packet) => {
            for suggestion in &mut packet.suggestions {
                suggestion.tooltip.iter_mut().for_each(list);
            }
        }
        _ => {}
    }
}

fn list_raw_text(raw: &mut RawText<'static>, names: &impl NameLookup) {
    if !raw.as_bytes().contains(&b'#') {
        return;
    }
    let listed = raw
        .to_text()
        .map(|text| listed_text(&text, names).map(|text| RawText::from_text(&text)));
    match listed {
        Ok(Some(Ok(listed))) => *raw = listed,
        Ok(None) => {}
        Ok(Some(Err(error))) | Err(error) => {
            warn!("the tags of a text stay named: {error}");
        }
    }
}

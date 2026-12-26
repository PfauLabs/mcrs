use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;

pub(crate) fn chat_type_id(
    registries: Option<&Registries>,
    key: ResourceLocation<'_>,
) -> Option<ChatTypeId> {
    let id = registries?.registry::<ChatType>()?.by_name(key)?;
    Some(ChatTypeId(u32::from(id.number())))
}

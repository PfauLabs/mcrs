use crate::command_chat::ChatSender;
use mcrs_minecraft_command_context::CommandFailure;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::{IntoText, Text};
use mcrs_minecraft_vanilla_command_set::VanillaContext;

pub(crate) fn chat_type(
    context: &VanillaContext,
    key: ResourceLocation<'static>,
) -> Result<ChatTypeId, CommandFailure> {
    let id = context
        .lookup()
        .registry_lookup()
        .registries
        .and_then(|registries| registries.registry::<ChatType>())
        .and_then(|registry| registry.by_name(key))
        .ok_or_else(|| {
            tracing::error!(%key, "the synced registries hold no such chat type");
            CommandFailure::failed()
        })?;
    Ok(ChatTypeId(u32::from(id.number())))
}

pub(crate) fn sender(context: &VanillaContext, state: &SourceState) -> ChatSender {
    match (state.player, state.mob) {
        (Some(session), _) => match context.targets().players.get(session) {
            Some(player) => ChatSender {
                uuid: Some(player.uuid),
                name: player.display_name(),
            },
            None => ChatSender {
                uuid: None,
                name: Text::default(),
            },
        },
        (None, Some(mob)) => ChatSender {
            uuid: None,
            name: context
                .lookup()
                .body(mob)
                .map(|view| view.display_name())
                .unwrap_or_default(),
        },
        (None, None) => ChatSender {
            uuid: None,
            name: "Server".into_text(),
        },
    }
}

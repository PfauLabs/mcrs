use crate::chat_event::ChatSender;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_command_context::{CommandFailure, SERVER_NAME};
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_vanilla_command_set::VanillaContext;

pub(crate) fn chat_type_id(
    registries: Option<&Registries>,
    key: ResourceLocation<'_>,
) -> Option<ChatTypeId> {
    let id = registries?.registry::<ChatType>()?.by_name(key)?;
    Some(ChatTypeId(u32::from(id.number())))
}

pub(crate) fn chat_type(
    context: &VanillaContext,
    key: ResourceLocation<'static>,
) -> Result<ChatTypeId, CommandFailure> {
    chat_type_id(context.lookup().registry_lookup().registries, key).ok_or_else(|| {
        tracing::error!(%key, "the synced registries hold no such chat type");
        CommandFailure::failed()
    })
}

pub(crate) struct ChatSource {
    pub(crate) player: Option<Entity>,
    pub(crate) sender: ChatSender,
    pub(crate) recipient: Option<PacketTarget>,
}

pub(crate) fn source(
    context: &VanillaContext,
    state: &SourceState,
) -> Result<ChatSource, CommandFailure> {
    let (player, sender, recipient) = match (state.player, state.mob) {
        (Some(session), _) => {
            let player = context.targets().players.get(session).ok_or_else(|| {
                tracing::error!(?state.player, "the source player is not in the command targets");
                CommandFailure::failed()
            })?;
            let sender = ChatSender {
                uuid: Some(player.uuid),
                name: player.display_name(),
            };
            (player.entity, sender, Some(session))
        }
        (None, Some(mob)) => {
            let body = context.lookup().body(mob);
            let name = body.map(|view| view.display_name()).unwrap_or_default();
            (None, ChatSender { uuid: None, name }, None)
        }
        (None, None) => {
            let name = SERVER_NAME.into_text();
            (
                None,
                ChatSender { uuid: None, name },
                Some(PlayerSession::SERVER),
            )
        }
    };
    Ok(ChatSource {
        player,
        sender,
        recipient: recipient.map(PacketTarget::SinglePlayer),
    })
}

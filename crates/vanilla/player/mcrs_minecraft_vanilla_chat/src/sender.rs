use crate::command_chat::ChatSender;
use mcrs_minecraft_command_context::CommandFailure;
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_resource::ResourceLocation;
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

pub(crate) struct ChatSource {
    pub(crate) sender: ChatSender,
    pub(crate) recipient: Option<PacketTarget>,
}

pub(crate) fn source(
    context: &VanillaContext,
    state: &SourceState,
) -> Result<ChatSource, CommandFailure> {
    let name = context
        .targets()
        .source_name(state, |mob| {
            Some(
                context
                    .lookup()
                    .body(mob)
                    .map(|view| view.display_name())
                    .unwrap_or_default(),
            )
        })
        .ok_or_else(|| {
            tracing::error!(?state.player, "the source player is not in the command targets");
            CommandFailure::failed()
        })?;
    let (uuid, recipient) = match (state.player, state.mob) {
        (Some(session), _) => (
            context
                .targets()
                .players
                .get(session)
                .map(|player| player.uuid),
            Some(PacketTarget::SinglePlayer(session)),
        ),
        (None, Some(_)) => (None, None),
        (None, None) => (
            None,
            Some(PacketTarget::SinglePlayer(PlayerSession::SERVER)),
        ),
    };
    Ok(ChatSource {
        sender: ChatSender { uuid, name },
        recipient,
    })
}

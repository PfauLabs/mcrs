use bevy_ecs::resource::Resource;
use bytes::Bytes;
use mcrs_minecraft_command::{CommandLevel, NoLookup, Source};
use mcrs_minecraft_command_context::{CommandSet, SetGraph};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_protocol::{Error, Packet, Result};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCommands;

#[derive(Resource, Clone, Debug)]
pub(crate) struct CommandTreePackets {
    by_level: [Bytes; 5],
}

impl CommandTreePackets {
    pub(crate) fn to_player(
        &self,
        session: PlayerSession,
        op_level: PlayerOpLevel,
    ) -> Option<OutboundPlayerPacket> {
        let packet = self.by_level.get(usize::from(op_level.clamped()))?.clone();
        Some(mcrs_minecraft_engine_bus::to(
            session,
            PacketPayload::Commands(packet),
        ))
    }

    pub(crate) fn new<S: CommandSet>(graph: &SetGraph<S>) -> Result<Self> {
        let mut by_level: [Bytes; 5] = Default::default();
        for (id, packet) in (0..).zip(&mut by_level) {
            let source = Source::new(CommandLevel::from(id), &NoLookup);
            let mut bytes = Vec::new();
            let tree = mcrs_minecraft_command::player_tree(graph, &source).map_err(Error::other)?;
            ClientboundCommands {
                nodes: tree.nodes,
                root: tree.root,
            }
            .encode_with_id(&mut bytes)?;
            *packet = Bytes::from(bytes);
        }
        Ok(Self { by_level })
    }
}

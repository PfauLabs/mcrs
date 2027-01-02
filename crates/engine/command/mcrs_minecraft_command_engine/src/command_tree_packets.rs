use bytes::Bytes;
use mcrs_minecraft_command::{CommandLevel, NoLookup, Source, WireArgument};
use mcrs_minecraft_command_context::{CommandSet, SetGraph};
use mcrs_minecraft_engine_shared::CommandTreePackets;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCommands;
use mcrs_minecraft_wire::Error;

#[derive(Debug, thiserror::Error)]
pub(crate) enum CommandTreeError<E: core::error::Error + 'static> {
    #[error(transparent)]
    Argument(E),
    #[error(transparent)]
    Packet(#[from] Error),
}

pub(crate) fn encode_trees<S: CommandSet>(
    graph: &SetGraph<S>,
) -> Result<CommandTreePackets, CommandTreeError<<S::Argument as WireArgument>::WireError>> {
    let mut by_level: [Bytes; 5] = Default::default();
    for (id, packet) in (0..).zip(&mut by_level) {
        let source = Source::new(CommandLevel::from(id), &NoLookup);
        let mut bytes = Vec::new();
        let tree = mcrs_minecraft_command::player_tree(graph, &source)
            .map_err(CommandTreeError::Argument)?;
        ClientboundCommands {
            nodes: tree.nodes,
            root: tree.root,
        }
        .encode_with_id(&mut bytes)?;
        *packet = Bytes::from(bytes);
    }
    Ok(CommandTreePackets::new(by_level))
}

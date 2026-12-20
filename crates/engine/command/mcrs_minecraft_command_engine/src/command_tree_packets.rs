use bytes::Bytes;
use mcrs_minecraft_command::{CommandLevel, NoLookup, Source};
use mcrs_minecraft_command_context::{CommandSet, SetGraph};
use mcrs_minecraft_engine_shared::CommandTreePackets;
use mcrs_minecraft_protocol::{Error, Packet, Result};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCommands;

pub(crate) fn encode_trees<S: CommandSet>(graph: &SetGraph<S>) -> Result<CommandTreePackets> {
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
    Ok(CommandTreePackets::new(by_level))
}

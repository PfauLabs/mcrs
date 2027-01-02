use anyhow::Context as _;
use bevy::app::App;
use bevy::ecs::entity::Entity;
use mcrs_minecraft_client_session::GAME_CLIENTBOUND;
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_wire::Encode;

pub fn receive<P: Packet + Encode>(
    app: &mut App,
    connection: Entity,
    packet: &P,
) -> anyhow::Result<()> {
    receive_together(app, connection, std::slice::from_ref(packet))
}

pub fn receive_together<P: Packet + Encode>(
    app: &mut App,
    connection: Entity,
    packets: &[P],
) -> anyhow::Result<()> {
    for packet in packets {
        let mut data = Vec::new();
        packet.encode(&mut data)?;
        let trigger = PacketDispatcher::clientbound()
            .with_play(GAME_CLIENTBOUND)
            .dispatch(P::STATE, P::ID, &data)
            .map_err(|malformed| anyhow::anyhow!("{malformed:?}"))?
            .context("the game state of the client reads the packet")?;
        trigger.raise(app.world_mut().commands(), connection, data.into());
    }
    app.world_mut().flush();
    Ok(())
}

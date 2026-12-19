use crate::publish_player_tiles::publish_leave_message;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Query, Res, ResMut, With};
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_flow::queue_player_save;
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::{
    CaptureCause, GameProfile, InboundPlayerDespawn, OutboundPlayerReleased, Replicated, TileEvents,
};

pub fn despawn_inbound_player(
    mut reader: MessageReader<InboundPlayerDespawn>,
    index: Res<DimPlayerIndex>,
    players: Query<(Option<&GameProfile>, Option<&Replicated>), With<Player>>,
    mut events: Option<ResMut<TileEvents>>,
    mut console: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    for msg in reader.read() {
        if let Some(&entity) = index.0.get(&msg.session)
            && let Ok((profile, replicated)) = players.get(entity)
        {
            if let (Some(profile), Some(replicated), Some(events)) =
                (profile, replicated, events.as_deref_mut())
            {
                publish_leave_message(events, replicated, profile, &mut console);
            }
            let session = msg.session;
            commands.queue(move |world: &mut World| {
                queue_player_save(world, entity, Some(session), CaptureCause::Leave);
                world.despawn(entity);
            });
        } else {
            let session = msg.session;
            commands.queue(move |world: &mut World| {
                world.write_message(OutboundPlayerReleased { session });
            });
        }
    }
}

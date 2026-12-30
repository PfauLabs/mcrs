use crate::joined_game::CurrentDimension;
use crate::registries::SessionSet;
use crate::session::session_boundary;
use bevy::app::{App, Plugin, Update};
use bevy::ecs::prelude::{
    Commands, Component, DetectChanges, Entity, Insert, IntoScheduleConfigs, Local, On, Query, Res,
    Resource, SystemCondition, With, resource_exists, resource_exists_and_changed,
};
use bevy::time::{Real, Time};
use mcrs_minecraft_client_connection::{
    ClientNetworkSystems, ConnectionEnded, PlayConnection, SentViewDistance,
};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_network::join;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundChunkCacheRadius, ClientboundLogin, ClientboundSetChunkCacheCenter,
};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation;
use mcrs_voxel::ColumnPos;
use std::time::Duration;

const SMALLER_VIEW_DISTANCE_WAIT: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerViewPlugin;

impl Plugin for PlayerViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_set_chunk_cache_center)
            .add_observer(on_chunk_cache_radius)
            .add_observer(on_login)
            .add_observer(on_dimension_change)
            .add_message::<ConnectionEnded>()
            .add_systems(
                Update,
                forget_view_center
                    .in_set(SessionSet::Clear)
                    .after(ClientNetworkSystems::Receive)
                    .run_if(session_boundary),
            )
            .add_systems(
                Update,
                send_view_distance
                    .after(ClientNetworkSystems::Receive)
                    .before(ClientNetworkSystems::Flush)
                    .run_if(
                        resource_exists::<Time<Real>>.and_then(
                            resource_exists_and_changed::<RequestedViewDistance>
                                .or_else(view_distance_unsent),
                        ),
                    ),
            );
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct ChunkCacheCenter(pub ColumnPos);

#[derive(Component, Clone, Copy, Debug)]
pub struct ChunkCacheRadius(pub i32);

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestedViewDistance(pub u8);

fn view_distance_unsent(
    requested: Option<Res<RequestedViewDistance>>,
    connections: Query<(&SentViewDistance, &ConnectionState)>,
) -> bool {
    let (Some(requested), Ok((sent, state))) = (requested, connections.single()) else {
        return false;
    };
    *state == ConnectionState::Game && sent.0 != requested.0
}

fn send_view_distance(
    time: Res<Time<Real>>,
    requested: Res<RequestedViewDistance>,
    mut changed_at: Local<Duration>,
    mut connections: Query<(PlayConnection, &mut SentViewDistance)>,
) {
    let now = time.elapsed();
    if requested.is_changed() {
        *changed_at = now;
    }
    let Ok((connection, mut sent)) = connections.single_mut() else {
        return;
    };
    let Some(mut connection) = connection.writer() else {
        return;
    };
    if requested.0 == sent.0 {
        return;
    }
    if requested.0 < sent.0 && now.saturating_sub(*changed_at) < SMALLER_VIEW_DISTANCE_WAIT {
        return;
    }
    connection.write_packet(&ServerboundClientInformation(join::client_information(
        requested.0,
    )));
    if sent.0 != requested.0 {
        sent.0 = requested.0;
    }
}

fn on_set_chunk_cache_center(
    event: On<Received<ClientboundSetChunkCacheCenter>>,
    mut commands: Commands,
) {
    let Some(center) = event.packet() else {
        return;
    };
    commands
        .entity(event.entity)
        .insert(ChunkCacheCenter(ColumnPos::new(center.x.0, center.z.0)));
}

fn on_chunk_cache_radius(event: On<Received<ClientboundChunkCacheRadius>>, mut commands: Commands) {
    let Some(radius) = event.packet() else {
        return;
    };
    commands
        .entity(event.entity)
        .insert(ChunkCacheRadius(radius.radius.0));
}

fn on_dimension_change(event: On<Insert<CurrentDimension>>, mut commands: Commands) {
    commands
        .entity(event.entity)
        .try_remove::<ChunkCacheCenter>();
}

fn forget_view_center(centred: Query<Entity, With<ChunkCacheCenter>>, mut commands: Commands) {
    for connection in &centred {
        commands.entity(connection).try_remove::<ChunkCacheCenter>();
    }
}

fn on_login(event: On<Received<ClientboundLogin>>, mut commands: Commands) {
    let Some(login) = event.packet() else {
        return;
    };
    commands
        .entity(event.entity)
        .insert(ChunkCacheRadius(login.chunk_radius.0));
}

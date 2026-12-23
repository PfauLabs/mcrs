use bevy::app::{App, Plugin, Update};
use bevy::ecs::prelude::{
    Commands, Component, DetectChanges, IntoScheduleConfigs, Local, On, Query, Res, Resource,
    SystemCondition, SystemSet, resource_exists, resource_exists_and_changed,
};
use bevy::math::DVec3;
use bevy::time::{Real, Time};
use mcrs_minecraft_client_connection::{ClientConnection, ClientNetworkSystems, SentViewDistance};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_network::join;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_clientbound::PositionFlags;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundChunkCacheRadius, ClientboundLogin, ClientboundPlayerPosition,
    ClientboundSetChunkCacheCenter,
};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundClientInformation;
use mcrs_voxel::ColumnPos;
use std::time::Duration;

const SMALLER_VIEW_DISTANCE_WAIT: Duration = Duration::from_millis(600);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewDistanceSystems;

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerViewPlugin;

impl Plugin for PlayerViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_player_position)
            .add_observer(on_set_chunk_cache_center)
            .add_observer(on_chunk_cache_radius)
            .add_observer(on_login)
            .add_systems(
                Update,
                send_view_distance
                    .in_set(ViewDistanceSystems)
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerTeleport {
    pub teleport_id: i32,
    pub position: DVec3,
    pub velocity: DVec3,
    pub look: Look,
    pub flags: PositionFlags,
}

#[derive(Component, Default, Debug)]
pub struct PendingTeleports(pub Vec<ServerTeleport>);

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
    mut connections: Query<(
        &mut ClientConnection,
        &mut SentViewDistance,
        &ConnectionState,
    )>,
) {
    let now = time.elapsed();
    if requested.is_changed() {
        *changed_at = now;
    }
    let Ok((mut connection, mut sent, state)) = connections.single_mut() else {
        return;
    };
    if *state != ConnectionState::Game || requested.0 == sent.0 {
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

fn on_player_position(event: On<Received<ClientboundPlayerPosition>>, mut commands: Commands) {
    let Some(position) = event.packet() else {
        return;
    };
    let teleport = ServerTeleport {
        teleport_id: position.teleport_id.0,
        position: position.position,
        velocity: position.velocity,
        look: position.look,
        flags: position.flags,
    };
    commands
        .entity(event.entity)
        .entry::<PendingTeleports>()
        .or_default()
        .and_modify(move |mut pending| pending.0.push(teleport));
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

fn on_login(event: On<Received<ClientboundLogin>>, mut commands: Commands) {
    let Some(login) = event.packet() else {
        return;
    };
    commands
        .entity(event.entity)
        .insert(ChunkCacheRadius(login.chunk_radius.0));
}

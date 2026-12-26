use bevy_app::{App, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query, ResMut};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::{PlayerSession, Session, SessionAnchors, SessionPlacement};

use crate::dim_inputs::DimInputs;
use crate::session::HostAnchorRef;
use mcrs_minecraft_engine_channel::{OnlinePlayers, ToDim};
use mcrs_minecraft_engine_connection::server_side_connection_event::{Join, Leave};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerDespawn};

#[derive(Component, Debug)]
pub struct Departing {
    pub dim: Entity,
    pub session: PlayerSession,
    pub profile: GameProfile,
}

#[derive(Component, Debug)]
#[component(storage = "SparseSet")]
pub struct LeaveUnreported;

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "disconnect::on_player_disconnect", skip_all)
)]
fn on_player_disconnect(
    trigger: On<Remove<ServerSideConnection>>,
    connections: Query<&HostAnchorRef>,
    sessions: Query<(&Session, &SessionPlacement, Option<&GameProfile>)>,
    mut dim_channels: ResMut<DimInputs>,
    mut commands: Commands,
) {
    let Ok(&HostAnchorRef(host_anchor)) = connections.get(trigger.event().entity) else {
        return;
    };
    commands.entity(host_anchor).try_despawn();
    let Ok((&Session(session), placement, profile)) = sessions.get(host_anchor) else {
        return;
    };
    let place = placement.place();
    let Some(dim) = place.dim() else {
        return;
    };
    let releasing =
        dim_channels.send_control(dim, ToDim::Despawn(InboundPlayerDespawn { session }));
    if !place.in_world() {
        return;
    }
    let Some(profile) = profile.cloned() else {
        return;
    };
    if releasing {
        commands.spawn((
            Departing {
                dim,
                session,
                profile,
            },
            LeaveUnreported,
        ));
    } else {
        commands.trigger(Leave { profile });
    }
}

fn report_leave(
    removed: On<Remove<LeaveUnreported>>,
    departing: Query<&Departing>,
    mut commands: Commands,
) {
    if let Ok(departing) = departing.get(removed.event().entity) {
        commands.trigger(Leave {
            profile: departing.profile.clone(),
        });
    }
}

fn record_online_player(
    join: On<Join>,
    connections: Query<&HostAnchorRef>,
    sessions: Query<(&Session, &GameProfile)>,
    mut online: ResMut<OnlinePlayers>,
) {
    if let Ok(&HostAnchorRef(anchor)) = connections.get(join.entity)
        && let Ok((&Session(session), profile)) = sessions.get(anchor)
    {
        online.insert(profile.id, profile.username.clone(), session);
    }
}

fn forget_online_player(leave: On<Leave>, mut online: ResMut<OnlinePlayers>) {
    online.remove(leave.profile.id, &leave.profile.username);
}

pub struct DisconnectProtocolPlugin;

impl Plugin for DisconnectProtocolPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SessionAnchors>();
        app.init_resource::<OnlinePlayers>();
        app.add_observer(record_online_player);
        app.add_observer(forget_online_player);
        app.add_observer(on_player_disconnect);
        app.add_observer(report_leave);
    }
}

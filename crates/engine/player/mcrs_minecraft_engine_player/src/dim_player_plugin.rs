use crate::cell_crossing::RemoteTickets;
use crate::client_view_distance::on_client_view_distance;
use crate::consume_inbound_player_spawn::{InboundPlayerSpawnSet, consume_inbound_player_spawn};
use crate::departure::PlayerTransfer;
use crate::despawn_inbound_player::{InboundPlayerDespawnSet, despawn_inbound_player};
use crate::movement::MovementPlugin;
use crate::op_level::{refresh_op_levels, send_op_level};
use crate::persistence;
use crate::player_dimension_change::receive_transfers;
use crate::player_order::{OrderedPlayer, obey_orders};
use crate::pose_systems::PoseSystems;
use crate::publish_pose::{OwnPoseEntries, publish_pose};
use crate::send_own_attributes::send_own_attributes;
use crate::swing::PlayerSwingPlugin;
use bevy_app::{App, FixedPreUpdate, FixedUpdate, Plugin, Update};
use bevy_ecs::message::MessageReader;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::{
    on_message, resource_exists, resource_exists_and_changed,
};
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_column_streams::ColumnStreamPlugin;
use mcrs_minecraft_engine_columns::SaveRequest;
use mcrs_minecraft_engine_entity::{ChangeDimensionRequest, Player};
use mcrs_minecraft_engine_player_state::{
    ClientInfoPlugin, GameModePlugin, GameModeSendSet, LoadedClientPlugin, OwnAttributesSet,
    PlayerSprintingPlugin, ShiftKeyPlugin,
};
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::{
    AnnounceOpLevel, AnswerOpLevel, DefaultGameMode, DimInboxDrain, InboundPlayerDespawn,
    InboundPlayerPacket, InboundPlayerSpawn, OpLevelAnnounced, OpList, OutboundPlayerReleased,
};
use mcrs_minecraft_engine_tick::{GameTickSystems, TickSet};
use mcrs_minecraft_pose::Pose;

pub struct DimPlayerPlugin;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InboundDispatch;

impl Plugin for DimPlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DefaultGameMode>();
        if !app.is_plugin_added::<persistence::PlayerPersistencePlugin>() {
            app.add_plugins(persistence::PlayerPersistencePlugin);
        }
        app.init_resource::<persistence::PlayerSaveQueue>();
        app.init_resource::<RemoteTickets>();
        app.init_resource::<DimPlayerIndex>();
        app.add_message::<ChangeDimensionRequest>();
        app.add_message::<PlayerTransfer>();
        app.add_plugins((MovementPlugin, ColumnStreamPlugin, GameModePlugin));
        app.add_message::<OpLevelAnnounced>();
        app.configure_sets(Update, (AnnounceOpLevel, AnswerOpLevel).chain());
        if !app.is_plugin_added::<ClientInfoPlugin>() {
            app.add_plugins(ClientInfoPlugin);
        }
        app.add_observer(on_client_view_distance);
        app.add_plugins((PlayerSprintingPlugin, ShiftKeyPlugin));
        if let Err(error) = app.try_register_required_components::<Player, Pose>() {
            tracing::error!("a player does not require its pose: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, OwnPoseEntries>() {
            tracing::error!("a player does not require its own pose entries: {error}");
        }
        app.add_plugins((LoadedClientPlugin, PlayerSwingPlugin));
        app.configure_sets(
            FixedUpdate,
            (
                PoseSystems::Select
                    .in_set(TickSet::Simulate)
                    .in_set(GameTickSystems),
                PoseSystems::Publish
                    .in_set(TickSet::Project)
                    .before(OwnAttributesSet),
            ),
        );
        app.add_systems(FixedUpdate, publish_pose.in_set(PoseSystems::Publish));
        app.add_systems(
            FixedPreUpdate,
            receive_transfers
                .run_if(on_message::<PlayerTransfer>)
                .in_set(DimInboxDrain::After),
        );
        app.add_systems(
            FixedPreUpdate,
            dispatch_inbound_to_dim
                .run_if(on_message::<InboundPlayerPacket>)
                .in_set(InboundDispatch)
                .after(DimInboxDrain::After),
        );
        app.add_message::<OrderedPlayer>();
        app.add_systems(
            FixedPreUpdate,
            obey_orders
                .run_if(on_message::<OrderedPlayer>)
                .in_set(DimInboxDrain::After)
                .after(receive_transfers),
        );
        add_join_and_leave(app);
        app.add_systems(
            FixedUpdate,
            send_own_attributes
                .in_set(TickSet::Project)
                .in_set(OwnAttributesSet),
        );
        app.add_message::<OutboundPlayerReleased>();
        app.add_systems(
            FixedUpdate,
            (
                persistence::autosave_players.run_if(resource_exists::<SaveRequest>),
                persistence::finish_player_saves.run_if(persistence::player_saves_pending),
            )
                .chain()
                .in_set(TickSet::Output),
        );
    }
}

fn dispatch_inbound_to_dim(
    mut reader: MessageReader<InboundPlayerPacket>,
    index: Res<DimPlayerIndex>,
    mut commands: Commands,
) {
    for msg in reader.read() {
        let Some(&in_dim_entity) = index.0.get(&msg.session) else {
            continue;
        };
        tracing::debug!(
            packet_id = msg.id,
            in_dim_entity = ?in_dim_entity,
            "dispatch_inbound_to_dim: routing packet to dim entity"
        );
        if let Some(trigger) = msg.trigger {
            trigger.raise(commands.reborrow(), in_dim_entity, msg.data.clone());
        }
    }
}

fn add_join_and_leave(app: &mut App) {
    app.add_systems(
        Update,
        (
            (
                consume_inbound_player_spawn
                    .run_if(on_message::<InboundPlayerSpawn>)
                    .in_set(InboundPlayerSpawnSet),
                refresh_op_levels.run_if(resource_exists_and_changed::<OpList>),
                send_op_level,
            )
                .chain()
                .in_set(AnnounceOpLevel),
            despawn_inbound_player
                .run_if(on_message::<InboundPlayerDespawn>)
                .after(consume_inbound_player_spawn)
                .after(GameModeSendSet),
        ),
    );
    app.configure_sets(
        Update,
        (
            InboundPlayerDespawnSet::Drop,
            InboundPlayerDespawnSet::Close,
        )
            .chain()
            .after(consume_inbound_player_spawn)
            .before(despawn_inbound_player),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::schedule::{InternedSystemSet, IntoSystemSet, ScheduleBuildError};

    #[test]
    fn a_despawn_is_handled_after_a_spawn_drained_in_the_same_tick() {
        let forbidden = [
            ForbiddenOrder {
                after: despawn_inbound_player.into_system_set().intern(),
                before: InboundPlayerSpawnSet.intern(),
            },
            ForbiddenOrder {
                after: GameModeSendSet.intern(),
                before: AnnounceOpLevel.intern(),
            },
            ForbiddenOrder {
                after: despawn_inbound_player.into_system_set().intern(),
                before: GameModeSendSet.intern(),
            },
        ];
        for ForbiddenOrder { after, before } in forbidden {
            let mut app = App::new();
            app.add_plugins(DimPlayerPlugin);
            app.add_systems(Update, (|| {}).after(after).before(before));
            let built = app.world_mut().schedule_scope(Update, |world, schedule| {
                schedule.initialize(world).map(|_| ())
            });
            assert!(
                matches!(
                    built,
                    Err(ScheduleBuildError::CrossDependency(_)
                        | ScheduleBuildError::DependencySort(_)
                        | ScheduleBuildError::SetsHaveOrderButIntersect(_))
                ),
                "{after:?} before {before:?}: {built:?}"
            );
        }
    }

    struct ForbiddenOrder {
        after: InternedSystemSet,
        before: InternedSystemSet,
    }
}

use crate::click::Click;
use crate::despawn_inbound_player::despawn_inbound_player;
use crate::item_cooldowns::ItemCooldowns;
use crate::pose_systems::PoseSystems;
use crate::publish_pose::{OwnPoseEntries, publish_pose};
use crate::send_own_attributes::send_own_attributes;
use crate::use_packets::{on_client_tick_end, on_interact, on_use_item, on_use_item_on};
use bevy_app::{App, FixedPostUpdate, FixedPreUpdate, FixedUpdate, Plugin, Update};
use bevy_ecs::message::MessageReader;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_block_update::VoxelUpdateSet;
use mcrs_minecraft_engine_column_streams::ColumnStreamPlugin;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::MotionPassPlugin;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_mob_attributes::AttributeChanged;
use mcrs_minecraft_engine_player_flow::{
    InboundPlayerDespawnSet, InboundPlayerSpawnSet, PlayerFlowPlugin,
};
use mcrs_minecraft_engine_player_state::{
    ClientInfoPlugin, GameModePlugin, GameModeSendSet, LoadedClientPlugin, MovementPlugin,
    OwnAttributesSet, PlayerMotionSet, PlayerSprintingPlugin, ShiftKeyPlugin,
};
use mcrs_minecraft_engine_player_swing::PlayerSwingPlugin;
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::{
    DimInboxDrain, InboundPlayerDespawn, InboundPlayerPacket, PlayerEnteredWorld,
};
use mcrs_minecraft_engine_tick::{GameTickSystems, TickSet};
use mcrs_minecraft_pose::Pose;

pub struct DimPlayerPlugin;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InboundDispatch;

impl Plugin for DimPlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            PlayerFlowPlugin,
            MovementPlugin,
            ColumnStreamPlugin,
            GameModePlugin,
        ));
        if !app.is_plugin_added::<ClientInfoPlugin>() {
            app.add_plugins(ClientInfoPlugin);
        }
        app.add_plugins((PlayerSprintingPlugin, ShiftKeyPlugin));
        if let Err(error) = app.try_register_required_components::<Player, Pose>() {
            tracing::error!("a player does not require its pose: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, OwnPoseEntries>() {
            tracing::error!("a player does not require its own pose entries: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, Click>() {
            tracing::error!("a player does not require its last click: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, ItemCooldowns>() {
            tracing::error!("a player does not require its item cooldowns: {error}");
        }
        app.add_observer(on_interact)
            .add_observer(on_use_item)
            .add_observer(on_use_item_on)
            .add_observer(on_client_tick_end);
        app.add_plugins((LoadedClientPlugin, PlayerSwingPlugin));
        if !app.is_plugin_added::<MotionPassPlugin>() {
            app.add_plugins(MotionPassPlugin);
        }
        app.configure_sets(
            FixedUpdate,
            (
                PoseSystems::Select
                    .in_set(TickSet::Simulate)
                    .in_set(GameTickSystems)
                    .before(MotionPass),
                PoseSystems::Publish
                    .in_set(TickSet::Project)
                    .after(DamageSet::Clamp)
                    .before(OwnAttributesSet),
            ),
        );
        app.add_message::<AttributeChanged>();
        app.add_message::<PlayerEnteredWorld>();
        app.configure_sets(
            FixedPostUpdate,
            PlayerMotionSet::Teleport.before(VoxelUpdateSet::NetworkSync),
        );
        app.add_systems(FixedUpdate, publish_pose.in_set(PoseSystems::Publish));
        app.add_systems(
            FixedPreUpdate,
            dispatch_inbound_to_dim
                .run_if(on_message::<InboundPlayerPacket>)
                .in_set(InboundDispatch)
                .after(DimInboxDrain::After)
                .after(PlayerMotionSet::OrderRequests),
        );
        app.add_systems(
            Update,
            despawn_inbound_player
                .run_if(on_message::<InboundPlayerDespawn>)
                .after(InboundPlayerSpawnSet)
                .after(InboundPlayerDespawnSet::Drop)
                .after(InboundPlayerDespawnSet::Close)
                .after(GameModeSendSet),
        );
        app.add_systems(
            FixedUpdate,
            send_own_attributes
                .run_if(on_message::<AttributeChanged>.or_else(on_message::<PlayerEnteredWorld>))
                .in_set(TickSet::Project)
                .in_set(OwnAttributesSet),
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
        msg.trigger
            .raise(commands.reborrow(), in_dim_entity, msg.data.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::schedule::{InternedSystemSet, IntoSystemSet, ScheduleBuildError};
    use mcrs_minecraft_engine_shared::AnnounceOpLevel;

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

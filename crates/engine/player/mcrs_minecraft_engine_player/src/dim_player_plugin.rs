use crate::despawn_inbound_player::despawn_inbound_player;
use crate::pose_systems::PoseSystems;
use crate::publish_player_data::{ShownPose, publish_player_data};
use crate::publish_player_entries::{
    EntrySourceChanged, PublishPlayerEntries, publish_player_entries,
};
use crate::send_own_attributes::send_own_attributes;
use bevy_app::{App, FixedPostUpdate, FixedPreUpdate, FixedUpdate, Plugin, Update};
use bevy_ecs::message::MessageReader;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::{any_match_filter, on_message};
use bevy_ecs::system::{
    Commands, Deferred, Local, ParamBuilder, QueryParamBuilder, Res, SystemParamBuilder,
};
use bevy_ecs::world::CommandQueue;
use mcrs_minecraft_engine_block_update::VoxelUpdateSet;
use mcrs_minecraft_engine_column_streams::ColumnStreamPlugin;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::{
    EntityDataAppExt, player_entries_changed, read_entry_components,
};
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_health::HealthSet;
use mcrs_minecraft_engine_mob_attributes::AttributeChanged;
use mcrs_minecraft_engine_player_flow::{
    InboundPlayerDespawnSet, InboundPlayerSpawnSet, PlayerFlowPlugin,
};
use mcrs_minecraft_engine_player_state::{
    AppearanceEntriesPlugin, ClientInfoPlugin, GameModePlugin, GameModeSendSet, LoadedClientPlugin,
    MovementPlugin, OwnAttributesSet, PlayerMotionSet, PlayerSprintingPlugin, ShiftKeyPlugin,
};
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::{
    DimInboxDrain, InboundPlayerDespawn, InboundPlayerPacket, PlayerEnteredWorld,
};
use mcrs_minecraft_engine_tick::{GameTickSystems, TickSet};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_numeric::scratch_capacity;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_field::entity_data_index::POSE;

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
        app.add_plugins((
            PlayerSprintingPlugin,
            ShiftKeyPlugin,
            AppearanceEntriesPlugin,
        ));
        if let Err(error) = app.try_register_required_components::<Player, Pose>() {
            tracing::error!("a player does not require its pose: {error}");
        }
        app.add_plugins(LoadedClientPlugin);
        app.configure_sets(
            FixedUpdate,
            (
                PoseSystems::Select
                    .in_set(TickSet::Simulate)
                    .in_set(GameTickSystems)
                    .before(MotionPass),
                PublishPlayerEntries
                    .in_set(TickSet::Project)
                    .after(HealthSet::Clamp)
                    .before(OwnAttributesSet),
            ),
        );
        app.add_message::<AttributeChanged>();
        app.add_message::<PlayerEnteredWorld>();
        app.configure_sets(
            FixedPostUpdate,
            PlayerMotionSet::Teleport.before(VoxelUpdateSet::NetworkSync),
        );
        app.entity_data(&[EntityType::Player])
            .entry::<ShownPose>(POSE);
        app.add_systems(
            FixedUpdate,
            (
                QueryParamBuilder::new(read_entry_components),
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
                ParamBuilder,
            )
                .build_system(publish_player_data)
                .run_if(player_entries_changed.or_else(on_message::<PlayerEnteredWorld>))
                .in_set(PublishPlayerEntries),
        );
        app.add_systems(
            FixedUpdate,
            publish_player_entries
                .run_if(
                    any_match_filter::<EntrySourceChanged>
                        .or_else(on_message::<PlayerEnteredWorld>),
                )
                .in_set(PublishPlayerEntries),
        );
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
    commands: Commands,
    mut queue: Deferred<CommandQueue>,
    mut queued: Local<usize>,
    mut queue_held: Local<usize>,
) {
    if scratch_capacity(*queued, *queue_held) < *queue_held {
        *queue = CommandQueue::default();
        *queue_held = 0;
    }
    *queued = 0;
    let mut commands = commands.rebound_to(&mut queue);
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
        *queued = queued.saturating_add(1);
    }
    *queue_held = (*queue_held).max(*queued);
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

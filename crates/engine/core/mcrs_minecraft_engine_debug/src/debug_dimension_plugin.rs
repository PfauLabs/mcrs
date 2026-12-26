use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::query::Added;
use bevy_ecs::query::Changed;
use bevy_ecs::query::Or;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_entity_motion_replication::MotionPublish;
use mcrs_minecraft_engine_player::Replicated;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_replication::DebugReceiver;
use mcrs_minecraft_replication::PlayerData;

use crate::DebugListeners;
use crate::DebugSet;
use crate::SetDebugValue;
use crate::debug_listeners::gather_listeners;
use crate::debug_listeners::has_listeners;
use crate::debug_listeners::operator_status;
use crate::debug_subscription::DebugSubscription;
use crate::debug_subscription::subscribe;
use crate::set_debug_value::publish_values;

#[derive(Clone)]
pub(crate) struct DebugDimensionPlugin;

impl Plugin for DebugDimensionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebugListeners>();
        app.init_resource::<TileEvents>();
        app.add_message::<SetDebugValue>();
        app.add_observer(subscribe);
        app.configure_sets(
            FixedUpdate,
            (
                DebugSet::Listen
                    .after(TickSet::ClientInput)
                    .before(TickSet::Simulate),
                DebugSet::Write
                    .after(TickSet::Simulate)
                    .before(DebugSet::Publish),
                DebugSet::Publish
                    .after(MotionPublish)
                    .in_set(TickSet::Project),
            ),
        );
        app.add_systems(
            FixedUpdate,
            (
                gather_listeners
                    .run_if(any_with_component::<DebugSubscription>.or_else(has_listeners))
                    .in_set(DebugSet::Listen),
                (
                    publish_receivers.run_if(any_with_component::<DebugSubscription>),
                    publish_values.run_if(on_message::<SetDebugValue>),
                )
                    .chain()
                    .in_set(DebugSet::Publish),
            ),
        );
    }
}

fn publish_receivers(
    players: Query<
        (&Replicated, &DebugSubscription, &PlayerOpLevel),
        Or<(
            Changed<DebugSubscription>,
            Changed<PlayerOpLevel>,
            Added<Replicated>,
        )>,
    >,
    mut events: ResMut<TileEvents>,
) {
    for (replicated, subscription, &level) in &players {
        let receiver = DebugReceiver {
            types: subscription.0,
            operator: operator_status(level),
        };
        events.push(
            replicated.tile,
            replicated.id,
            EntityEvent::Data(PlayerData::DebugReceiver(receiver).into()),
        );
    }
}

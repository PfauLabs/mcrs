use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::query::Added;
use bevy_ecs::query::Changed;
use bevy_ecs::query::Or;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::any_component_removed;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_debug_value::DebugGoals;
use mcrs_minecraft_debug_value::DebugTypes;
use mcrs_minecraft_debug_value::PathRoute;
use mcrs_minecraft_engine_entity_motion_replication::MotionPublish;
use mcrs_minecraft_engine_player::Replicated;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::TickSet;

use crate::DebugListeners;
use crate::DebugSet;
use crate::debug_listeners::gather_listeners;
use crate::debug_listeners::has_listeners;
use crate::debug_listeners::hears_goals;
use crate::debug_listeners::hears_paths;
use crate::debug_subscription::DebugSubscription;
use crate::debug_subscription::push_receiver;
use crate::debug_subscription::subscribe;
use crate::publish_values::clear_removed_values;
use crate::publish_values::publish_goals;
use crate::publish_values::publish_paths;

#[derive(Clone)]
pub(crate) struct DebugDimensionPlugin;

impl Plugin for DebugDimensionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebugListeners>();
        app.init_resource::<TileEvents>();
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
                    clear_removed_values.run_if(
                        any_component_removed::<PathRoute>
                            .or_else(any_component_removed::<DebugGoals>),
                    ),
                    publish_paths.run_if(hears_paths),
                    publish_goals.run_if(hears_goals),
                )
                    .chain()
                    .in_set(DebugSet::Publish),
            ),
        );
    }
}

fn publish_receivers(
    mut players: Query<
        (&Replicated, &mut DebugSubscription, &PlayerOpLevel),
        Or<(
            Changed<DebugSubscription>,
            Changed<PlayerOpLevel>,
            Added<Replicated>,
        )>,
    >,
    mut events: ResMut<TileEvents>,
) {
    for (replicated, mut subscription, &level) in &mut players {
        let DebugSubscription { current, lost } = *subscription;
        if !lost.is_empty() {
            push_receiver(&mut events, replicated, current.difference(lost), level);
            subscription.bypass_change_detection().lost = DebugTypes::NONE;
        }
        push_receiver(&mut events, replicated, current, level);
    }
}

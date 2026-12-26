use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_debug_value::DebugType;
use mcrs_minecraft_debug_value::DebugTypes;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_replication::OperatorStatus;

use crate::debug_subscription::DebugSubscription;
use crate::debug_subscription::operator_status;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugListeners(DebugTypes);

impl DebugListeners {
    const fn hears(self, kind: DebugType) -> bool {
        self.0.contains(kind)
    }
}

pub(crate) fn has_listeners(listeners: Res<DebugListeners>) -> bool {
    !listeners.0.is_empty()
}

#[must_use]
pub fn hears_paths(listeners: Res<DebugListeners>) -> bool {
    listeners.hears(DebugType::EntityPaths)
}

#[must_use]
pub fn hears_goals(listeners: Res<DebugListeners>) -> bool {
    listeners.hears(DebugType::GoalSelectors)
}

pub(crate) fn gather_listeners(
    players: Query<(&DebugSubscription, &PlayerOpLevel)>,
    mut listeners: ResMut<DebugListeners>,
) {
    let types = players
        .iter()
        .filter(|&(_, &level)| operator_status(level) == OperatorStatus::Operator)
        .fold(DebugTypes::NONE, |types, (subscription, _)| {
            types.union(subscription.current)
        });
    listeners.set_if_neq(DebugListeners(types));
}

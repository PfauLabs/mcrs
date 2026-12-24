use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};

use crate::active_use::ActiveUse;
use crate::click::Click;
use crate::correction::{MispredictedSlots, correct_predictions};
use crate::end_use::{
    cancel_lost_holds, cancel_on_death, cancel_on_leave, check_a_hold_without_slots,
    on_player_action, open_the_next_tick, start_the_next_life,
};
use crate::item_cooldowns::ItemCooldowns;
use crate::use_packets::{on_client_tick_end, on_interact, on_use_item, on_use_item_on};

pub struct ItemUsePlugin;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ItemUseSet;

impl Plugin for ItemUsePlugin {
    fn build(&self, app: &mut App) {
        require::<Click>(app);
        require::<ItemCooldowns>(app);
        require::<ActiveUse>(app);
        require::<MispredictedSlots>(app);
        app.init_resource::<BirthClock>()
            .add_observer(on_interact)
            .add_observer(on_use_item)
            .add_observer(on_use_item_on)
            .add_observer(on_client_tick_end)
            .add_observer(on_player_action)
            .add_observer(cancel_on_death)
            .add_observer(cancel_on_leave)
            .add_observer(check_a_hold_without_slots)
            .add_observer(start_the_next_life)
            .add_systems(
                FixedUpdate,
                (
                    (cancel_lost_holds, correct_predictions).chain(),
                    open_the_next_tick,
                )
                    .in_set(ItemUseSet)
                    .in_set(TickSet::Project),
            );
    }
}

fn require<C: Component + Default>(app: &mut App) {
    if let Err(error) = app.try_register_required_components::<Player, C>() {
        tracing::error!(
            "a player does not require {}: {error}",
            core::any::type_name::<C>()
        );
    }
}

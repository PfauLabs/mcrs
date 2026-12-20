use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use mcrs_minecraft_engine_inventory_menu::MenuPlugin;
use mcrs_minecraft_engine_slot_gate::Gate;
use mcrs_minecraft_engine_slot_gate::SlotGateAppExt;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::PlayerInventoryAction;
use crate::enchantment_effects::EnchantmentEffectsPlugin;
use crate::player_entity_type::PlayerEntityType;
use crate::player_entity_type::derive_player_entity_type;
use crate::player_policy::{ArmourGates, armour_place, armour_take};
use crate::restore_holders::hold_new_player;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerHoldersPlugin;

impl Plugin for PlayerHoldersPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuPlugin>() {
            app.add_plugins(MenuPlugin);
        }
        if !app.is_plugin_added::<EnchantmentEffectsPlugin>() {
            app.add_plugins(EnchantmentEffectsPlugin);
        }
        let place = match app.register_slot_gate(armour_place) {
            Ok(id) => Gate::Ask(id),
            Err(error) => {
                tracing::error!("an armour slot refuses each stack: {error}");
                Gate::Refuses
            }
        };
        let take = match app.register_slot_gate(armour_take) {
            Ok(id) => Gate::Ask(id),
            Err(error) => {
                tracing::error!("an armour slot refuses each take: {error}");
                Gate::Refuses
            }
        };
        app.insert_resource(ArmourGates { place, take })
            .init_resource::<PlayerEntityType>()
            .add_systems(
                FixedUpdate,
                derive_player_entity_type
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .in_set(TickSet::DomainInput),
            )
            .add_message::<PlayerInventoryAction>()
            .add_observer(hold_new_player);
    }
}

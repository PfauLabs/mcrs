use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_engine_inventory_click::MenuClickPlugin;
use mcrs_minecraft_engine_inventory_menu::MenuPlugin;
use mcrs_minecraft_engine_item_commit::CommitPlugin;
use mcrs_minecraft_engine_item_commit::InventorySet;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_player_holders::PlayerInventoryAction;

use crate::InventoryInput;
use crate::apply_inventory_input::apply_inventory_input;
use crate::forget_rejected_swap::forget_rejected_swap;
use crate::menu_queue::MenuQueue;
use crate::refuse_menu_of_dead::refuse_menu_of_dead;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryServerPlugin;

impl Plugin for InventoryServerPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuPlugin>() {
            app.add_plugins(MenuPlugin);
        }
        if !app.is_plugin_added::<MenuClickPlugin>() {
            app.add_plugins(MenuClickPlugin);
        }
        if !app.is_plugin_added::<CommitPlugin>() {
            app.add_plugins(CommitPlugin);
        }
        app.add_message::<InventoryInput>()
            .add_message::<PlayerInventoryAction>()
            .init_resource::<MenuQueue>()
            .init_resource::<BirthClock>()
            .add_systems(
                FixedUpdate,
                apply_inventory_input
                    .run_if(on_message::<InventoryInput>)
                    .in_set(InventorySet::Input),
            )
            .add_observer(forget_rejected_swap)
            .add_observer(refuse_menu_of_dead);
    }
}

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::query::Changed;
use bevy_ecs::schedule::common_conditions::{any_match_filter, on_message};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_player_state::OwnAttributesSet;
use mcrs_minecraft_engine_slots::{Selected, SlotChanged};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_player_holders::EnchantmentEffectsPlugin;

use crate::equipment_attributes::apply_equipment_attributes;
use crate::tool_wear::wear_tools;

#[derive(Debug, Default)]
pub struct EnchantmentPlugin;

impl Plugin for EnchantmentPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimensionEnchantmentPlugin);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct DimensionEnchantmentPlugin;

impl Plugin for DimensionEnchantmentPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EnchantmentEffectsPlugin>() {
            app.add_plugins(EnchantmentEffectsPlugin);
        }
        app.add_message::<SlotChanged>()
            .add_message::<BlockBroken>()
            .add_systems(
                FixedUpdate,
                (
                    apply_equipment_attributes
                        .run_if(
                            on_message::<SlotChanged>
                                .or_eager(any_match_filter::<Changed<Selected>>),
                        )
                        .in_set(TickSet::Project)
                        .before(OwnAttributesSet),
                    wear_tools
                        .run_if(on_message::<BlockBroken>)
                        .in_set(TickSet::WorldWrite)
                        .after(BlockSimulationSet),
                ),
            );
    }
}

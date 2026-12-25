use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::query::{Added, Changed};
use bevy_ecs::schedule::common_conditions::{any_match_filter, on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_enchantment_effects::EnchantmentEffects;
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_player_state::OwnAttributesSet;
use mcrs_minecraft_engine_shared::{PersistScope, PersistedAppExt};
use mcrs_minecraft_engine_slots::{Selected, SlotChanged};
use mcrs_minecraft_engine_tick::TickSet;

use crate::equipment_attributes::{
    CarriedEquipmentModifiers, EquipmentModifiers, apply_equipment_attributes,
};
use crate::tool_wear::{PendingWear, apply_wear, has_pending_wear, wear_tools};

const EQUIPMENT_MODIFIERS_KEYS: &[&str] = &["mcrs:equipment_modifiers"];

#[derive(Debug, Default)]
pub struct EnchantmentPlugin;

impl Plugin for EnchantmentPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app
            .register_persisted_as::<EquipmentModifiers, CarriedEquipmentModifiers>(
                EQUIPMENT_MODIFIERS_KEYS,
                PersistScope::TravelOnly,
            )
        {
            tracing::error!("equipment modifiers codec not registered: {error}");
        }
        app.add_dimension_plugin(DimensionEnchantmentPlugin);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct DimensionEnchantmentPlugin;

impl Plugin for DimensionEnchantmentPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SlotChanged>()
            .add_message::<BlockBroken>()
            .init_resource::<PendingWear>()
            .add_systems(
                FixedUpdate,
                (
                    apply_equipment_attributes
                        .run_if(
                            on_message::<SlotChanged>
                                .or_eager(any_match_filter::<Changed<Selected>>)
                                .or_eager(any_match_filter::<Added<EquipmentModifiers>>),
                        )
                        .run_if(resource_exists::<Baked<EnchantmentEffects>>)
                        .in_set(TickSet::Project)
                        .before(OwnAttributesSet),
                    (
                        wear_tools.run_if(on_message::<BlockBroken>),
                        apply_wear.run_if(has_pending_wear),
                    )
                        .chain()
                        .in_set(TickSet::WorldWrite)
                        .after(BlockSimulationSet)
                        .before(DamageSet::PlayerTick),
                ),
            );
    }
}

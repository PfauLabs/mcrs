use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::query::{Added, Changed};
use bevy_ecs::schedule::common_conditions::{any_match_filter, on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_enchantment_effects::EnchantmentEffects;
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_damage::{DamageSet, Damaged};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_effect::MobEffectSet;
use mcrs_minecraft_engine_player_state::OwnAttributesSet;
use mcrs_minecraft_engine_shared::{PersistScope, PersistedAppExt};
use mcrs_minecraft_engine_slots::{Selected, SlotChanged};
use mcrs_minecraft_engine_tick::TickSet;

use crate::equipment_attributes::{
    CarriedEquipmentModifiers, EquipmentModifiers, apply_equipment_attributes,
};
use crate::pending_actions::{EnchantmentSet, PendingActions, has_pending_actions};
use crate::react::react;
use crate::run_actions::run_actions;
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
            .add_message::<Damaged>()
            .init_resource::<PendingWear>()
            .init_resource::<PendingActions>()
            .configure_sets(
                FixedUpdate,
                (
                    EnchantmentSet::React,
                    EnchantmentSet::Filter,
                    EnchantmentSet::Run,
                )
                    .chain()
                    .in_set(TickSet::WorldWrite)
                    .after(BlockSimulationSet)
                    .before(DamageSet::Collect),
            )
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
                    react
                        .run_if(on_message::<Damaged>)
                        .run_if(resource_exists::<Baked<EnchantmentEffects>>)
                        .in_set(EnchantmentSet::React),
                    run_actions
                        .run_if(has_pending_actions)
                        .in_set(EnchantmentSet::Run)
                        .before(MobEffectSet::Write),
                    wear_tools
                        .run_if(on_message::<BlockBroken>)
                        .in_set(TickSet::WorldWrite)
                        .after(BlockSimulationSet)
                        .before(EnchantmentSet::Run),
                    apply_wear
                        .run_if(has_pending_wear)
                        .in_set(TickSet::WorldWrite)
                        .after(wear_tools)
                        .after(EnchantmentSet::Run)
                        .before(DamageSet::PlayerTick),
                ),
            );
    }
}

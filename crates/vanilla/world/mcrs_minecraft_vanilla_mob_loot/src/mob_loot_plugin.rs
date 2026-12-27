use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::{on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_damage::{DamageSet, Died};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_loot_table::BakedLoot;

use crate::drop_mob_loot::drop_mob_loot;
use crate::mob_loot_tables::MobLootTables;

#[derive(Clone, Copy, Debug, Default)]
pub struct MobLootPlugin;

impl Plugin for MobLootPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Died>().add_systems(
            FixedUpdate,
            drop_mob_loot
                .run_if(
                    resource_exists::<Baked<MobLootTables>>
                        .and_then(resource_exists::<Baked<BakedLoot>>)
                        .and_then(on_message::<Died>),
                )
                .after(DamageSet::Report)
                .in_set(TickSet::WorldWrite),
        );
    }
}

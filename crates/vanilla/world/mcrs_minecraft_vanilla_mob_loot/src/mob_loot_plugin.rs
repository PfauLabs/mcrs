use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_engine_block::FallStartSet;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_health::Died;
use mcrs_minecraft_vanilla_item_launch::PlayerDropSet;

use crate::drop_mob_loot::drop_mob_loot;

#[derive(Clone, Copy, Debug, Default)]
pub struct MobLootPlugin;

impl Plugin for MobLootPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        app.add_message::<Died>().add_systems(
            FixedUpdate,
            drop_mob_loot
                .run_if(on_message::<Died>)
                .in_set(DamageSet::Report)
                .before_ignore_deferred(PlayerDropSet)
                .after(FallStartSet),
        );
    }
}

use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::ChickenGoals;
use crate::CowGoals;
use crate::PigGoals;
use crate::SheepGoals;
use crate::VanillaAi;
use crate::path_costs::PathCostsPlugin;

pub struct VanillaMobAiPlugin;

impl Plugin for VanillaMobAiPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(PathCostsPlugin);
        app.add_dimension_plugin(MobAiPlugin::new(vanilla_ai, PANIC_CAUSES));
    }
}

fn vanilla_ai(entity_type: EntityType) -> Option<VanillaAi> {
    match entity_type {
        EntityType::Pig => Some(VanillaAi::Pig(PigGoals::default())),
        EntityType::Cow => Some(VanillaAi::Cow(CowGoals::default())),
        EntityType::Sheep => Some(VanillaAi::Sheep(SheepGoals::default())),
        EntityType::Chicken => Some(VanillaAi::Chicken(ChickenGoals::default())),
        _ => None,
    }
}

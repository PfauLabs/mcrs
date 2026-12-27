use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::FarmAnimal;
use crate::FarmAnimalGoals;
use crate::WolfGoals;
use crate::path_costs::PathCostsPlugin;
use crate::wolf_entity_data::WolfEntityDataPlugin;

pub struct VanillaMobAiPlugin;

impl Plugin for VanillaMobAiPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(PathCostsPlugin);
        app.add_dimension_plugin(MobAiPlugin::new(vanilla_ai, PANIC_CAUSES));
        app.add_dimension_plugin(MobAiPlugin::new(wild_wolf_ai, PANIC_CAUSES));
        app.add_dimension_plugin(WolfEntityDataPlugin);
    }
}

fn vanilla_ai(entity_type: EntityType) -> Option<FarmAnimalGoals> {
    let animal = match entity_type {
        EntityType::Pig => FarmAnimal::Pig,
        EntityType::Cow => FarmAnimal::Cow,
        EntityType::Sheep => FarmAnimal::Sheep,
        EntityType::Chicken => FarmAnimal::Chicken,
        _ => return None,
    };
    Some(FarmAnimalGoals::new(animal))
}

fn wild_wolf_ai(entity_type: EntityType) -> Option<WolfGoals> {
    (entity_type == EntityType::Wolf).then(WolfGoals::default)
}

use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::KindMindPlugin;
use mcrs_minecraft_entity_kind::kind;

use crate::FarmAnimalGoals;
use crate::farm_animal_goals::land_animal_path_costs;

pub struct PigPlugin;

impl Plugin for PigPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(KindMindPlugin::<kind::Pig, _>::new(
            || FarmAnimalGoals::new(1.25),
            land_animal_path_costs,
        ));
    }
}

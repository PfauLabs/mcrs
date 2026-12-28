use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::KindMindPlugin;
use mcrs_minecraft_entity_kind::kind;

use crate::FarmAnimalGoals;
use crate::farm_animal_goals::land_animal_path_costs;

pub struct CowPlugin;

impl Plugin for CowPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(KindMindPlugin::<kind::Cow, _>::new(
            || FarmAnimalGoals::new(2.0),
            land_animal_path_costs,
        ));
    }
}

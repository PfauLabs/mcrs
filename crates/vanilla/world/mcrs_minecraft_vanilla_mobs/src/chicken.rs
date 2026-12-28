use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::KindMindPlugin;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_pathfind::MalusTable;

use crate::FarmAnimalGoals;
use crate::farm_animal_goals::LAND_ANIMAL;

pub struct ChickenPlugin;

impl Plugin for ChickenPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(KindMindPlugin::<kind::Chicken, _>::new(
            || FarmAnimalGoals::new(1.4),
            || MalusTable::new(LAND_ANIMAL.into_iter().chain([(PathType::Water, 0.0)])),
        ));
    }
}

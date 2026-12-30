use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_engine_mob_ai::KindMindPlugin;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_pathfind::MalusTable;

use crate::FarmAnimalGoals;
use crate::farm_animal_goals::AFLOAT_PATH_FLAGS;
use crate::farm_animal_goals::LAND_ANIMAL;
use crate::farm_animal_goals::MOOSHROOM;
use crate::farm_animal_goals::land_animal_path_costs;

pub struct PigPlugin;

impl Plugin for PigPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Pig, _>::new(
                || FarmAnimalGoals::new(1.25),
                land_animal_path_costs,
            )
            .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

pub struct CowPlugin;

impl Plugin for CowPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Cow, _>::new(
                || FarmAnimalGoals::new(2.0),
                land_animal_path_costs,
            )
            .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

pub struct MooshroomPlugin;

impl Plugin for MooshroomPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Mooshroom, _>::new(
                || FarmAnimalGoals::with_habit(2.0, &MOOSHROOM),
                land_animal_path_costs,
            )
            .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

pub struct SheepPlugin;

impl Plugin for SheepPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Sheep, _>::new(
                || FarmAnimalGoals::new(1.25),
                land_animal_path_costs,
            )
            .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

pub struct ChickenPlugin;

impl Plugin for ChickenPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Chicken, _>::new(
                || FarmAnimalGoals::new(1.4),
                || MalusTable::new(LAND_ANIMAL.into_iter().chain([(PathType::Water, 0.0)])),
            )
            .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_mob_ai::KindMindPlugin;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_pathfind::MalusTable;

use crate::farm_animal_goals::AFLOAT_PATH_FLAGS;
use crate::idle_mob_goals::IdleMobGoals;

pub struct SpiderPlugin;

impl Plugin for SpiderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Spider, _>::new(IdleMobGoals::monster, MalusTable::default)
                .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

pub struct CaveSpiderPlugin;

impl Plugin for CaveSpiderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::CaveSpider, _>::new(IdleMobGoals::monster, MalusTable::default)
                .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

pub struct CreeperPlugin;

impl Plugin for CreeperPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Creeper, _>::new(IdleMobGoals::monster, MalusTable::default)
                .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

pub struct IronGolemPlugin;

impl Plugin for IronGolemPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(KindMindPlugin::<kind::IronGolem, _>::new(
            IdleMobGoals::iron_golem,
            MalusTable::default,
        ));
    }
}

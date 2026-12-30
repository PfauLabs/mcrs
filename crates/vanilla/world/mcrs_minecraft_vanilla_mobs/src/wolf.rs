use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_mob_ai::KindMindPlugin;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_pathfind::MalusTable;

use crate::WolfGoals;
use crate::farm_animal_goals::AFLOAT_PATH_FLAGS;

pub struct WolfPlugin;

impl Plugin for WolfPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::Wolf, _>::new(WolfGoals::default, MalusTable::default)
                .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}

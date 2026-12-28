use bevy_app::App;
use bevy_ecs::{lifecycle::Add, observer::On, system::Commands, system::Query};
use bevy_log::info;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_navigation::{PathAnswer, PathQuery};
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::{PathOrder, PathTarget};
use mcrs_voxel::BlockPos;

use crate::SPAWN;

/// Logs for each mob that can walk whether it has a way to the spawn point. No mob moves for this.
pub(crate) fn scout_plugin(app: &mut App) {
    app.add_dimension_plugin(|dimension: &mut App| {
        dimension.add_observer(ask_way_home).add_observer(report);
    });
}

fn ask_way_home(added: On<Add<Navigation>>, mut commands: Commands) {
    let order = PathOrder::to(PathTarget::Block(BlockPos::from(SPAWN)));
    let mob = added.event().entity;
    commands.spawn(PathQuery { mob, order });
}

fn report(added: On<Add<PathAnswer>>, answers: Query<&PathAnswer>, mut commands: Commands) {
    let query = added.event().entity;
    if let Ok(PathAnswer(answer)) = answers.get(query) {
        info!(way = ?answer.as_ref().map(|path| (path.status, path.nodes.len())));
    }
    commands.entity(query).despawn();
}

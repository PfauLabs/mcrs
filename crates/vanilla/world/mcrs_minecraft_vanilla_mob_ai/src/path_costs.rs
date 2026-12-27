use bevy_app::App;
use bevy_app::Plugin;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_pathfind::MobFlags;

const LAND_ANIMAL: [(PathType, f32); 2] =
    [(PathType::Fire, -1.0), (PathType::FireInNeighbor, 16.0)];

#[derive(Clone, Copy, Debug)]
pub(crate) struct PathCostsPlugin;

impl Plugin for PathCostsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(set_path_costs);
    }
}

fn set_path_costs(add: On<Add<Navigation>>, mobs: Query<&EntityType>, mut commands: Commands) {
    let mob = add.event().entity;
    if let Some(costs) = mobs.get(mob).ok().copied().and_then(path_costs) {
        let flags = MobFlags::default().union(MobFlags::FLOAT);
        commands.entity(mob).try_insert_if_new((costs, flags));
    }
}

fn path_costs(entity_type: EntityType) -> Option<MalusTable> {
    match entity_type {
        EntityType::Pig | EntityType::Cow | EntityType::Sheep => Some(MalusTable::new(LAND_ANIMAL)),
        EntityType::Chicken => Some(MalusTable::new(
            LAND_ANIMAL.into_iter().chain([(PathType::Water, 0.0)]),
        )),
        _ => None,
    }
}

use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_pathfind::PathTypeTable;

#[derive(Resource, Debug)]
pub(crate) struct PathTypes(pub(crate) PathTypeTable);

pub(crate) fn build_path_types(mut commands: Commands, tables: Res<Baked<Tables>>) {
    commands.insert_resource(PathTypes(PathTypeTable::new(&tables.collision)));
}

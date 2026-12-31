use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_player_flow::{apply_join_snapshot, snapshot_of_player_file};
use mcrs_minecraft_engine_shared::PersistedRegistry;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_save::read_player_dat;
use std::path::Path;

pub fn load_player_file(world: &mut World, player: Entity, dir: &Path, uuid: Uuid) {
    let file = read_player_dat(dir, uuid);
    let registry = world.resource::<PersistedRegistry>();
    let snapshot = snapshot_of_player_file(file, dir, uuid, registry);
    apply_join_snapshot(world, player, &snapshot);
}

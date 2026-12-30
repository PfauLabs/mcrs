use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Res, SystemParam};
use glam::DVec3;
use mcrs_minecraft_collision_query::{NoEntities, Tables, View};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_tick::travel::climbable;

#[derive(SystemParam)]
pub(crate) struct Surroundings<'w, 's> {
    world: WorldView<'w, 's>,
    tables: Option<Res<'w, Baked<Tables>>>,
}

impl Surroundings<'_, '_> {
    pub(crate) fn climbable(&self, dimension: Entity, position: DVec3) -> bool {
        let (Some(blocks), Some(tables)) = (self.world.get(dimension), self.tables.as_deref())
        else {
            return false;
        };
        let world = BlockWorld {
            blocks: &blocks,
            table: &tables.collision,
        };
        climbable(View::new(&world, &NoEntities, tables), position).is_some()
    }
}

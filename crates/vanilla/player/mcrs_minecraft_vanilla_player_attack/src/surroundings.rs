use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Res, SystemParam};
use glam::DVec3;
use mcrs_minecraft_block::entity_in_water;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_collision_query::{NoEntities, Tables, View};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_tick::travel::climbable;
use mcrs_minecraft_volume::BlockVolume;

#[derive(SystemParam)]
pub(crate) struct Surroundings<'w, 's> {
    world: WorldView<'w, 's>,
    definitions: Option<Res<'w, Blocks>>,
    tables: Option<Res<'w, Baked<Tables>>>,
}

impl Surroundings<'_, '_> {
    pub(crate) fn hold(&self, dimension: Entity, position: DVec3, bounds: Aabb) -> bool {
        let Some(blocks) = self.world.get(dimension) else {
            return false;
        };
        let in_water = self.definitions.as_deref().is_some_and(|definitions| {
            entity_in_water(definitions, bounds.min, bounds.max, |pos| {
                blocks.block(pos).ok()
            })
        });
        in_water
            || self.tables.as_deref().is_some_and(|tables| {
                let world = BlockWorld {
                    blocks: &blocks,
                    table: &tables.collision,
                };
                climbable(View::new(&world, &NoEntities, tables), position).is_some()
            })
    }
}

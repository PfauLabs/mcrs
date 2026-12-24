use bevy_derive::Deref;
use bevy_ecs::prelude::{Commands, Component, Entity, Query};
use bevy_ecs::system::SystemParam;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_engine_dimension::InDimension;

#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = SectionBlockEntities)]
pub struct InSection(pub Entity);

#[derive(Component, Debug, Default, Deref)]
#[relationship_target(relationship = InSection, linked_spawn)]
pub struct SectionBlockEntities(Vec<Entity>);

#[derive(Component, Clone, Copy, Debug, Deref)]
pub struct BlockEntityPos(pub BlockPos);

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable)]
pub struct BlockEntity(pub GeneratedBlockEntity);

#[derive(SystemParam)]
pub struct BlockEntities<'w, 's> {
    sections: Query<'w, 's, &'static SectionBlockEntities>,
    entities: Query<'w, 's, (&'static BlockEntityPos, &'static BlockEntity)>,
}

impl BlockEntities<'_, '_> {
    #[must_use]
    pub fn at(&self, section: Entity, pos: BlockPos) -> Option<(Entity, &GeneratedBlockEntity)> {
        self.sections.get(section).ok()?.iter().find_map(|&entity| {
            let (at, block_entity) = self.entities.get(entity).ok()?;
            (at.0 == pos).then_some((entity, &block_entity.0))
        })
    }
}

pub fn spawn_block_entities(
    mut commands: Commands,
    dim: InDimension,
    section: Entity,
    entries: impl IntoIterator<Item = GeneratedBlockEntity>,
) {
    for entry in entries {
        let pos = entry.position();
        commands.spawn((
            BlockEntityPos(BlockPos::new(pos.x, pos.y, pos.z)),
            dim,
            InSection(section),
            BlockEntity(entry),
        ));
    }
}

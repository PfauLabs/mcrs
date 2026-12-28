use bevy_derive::Deref;
use bevy_ecs::prelude::{Commands, Component, Entity, Query};
use bevy_ecs::system::SystemParam;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_entity::GeneratedBlockEntity;

#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = SectionBlockEntities)]
pub struct BlockEntityInSection(pub Entity);

#[derive(Component, Debug, Default, Deref)]
#[relationship_target(relationship = BlockEntityInSection, linked_spawn)]
pub struct SectionBlockEntities(Vec<Entity>);

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable)]
pub struct BlockEntity(pub GeneratedBlockEntity);

#[derive(SystemParam)]
pub struct BlockEntities<'w, 's> {
    sections: Query<'w, 's, &'static SectionBlockEntities>,
    entities: Query<'w, 's, &'static BlockEntity>,
}

impl BlockEntities<'_, '_> {
    #[must_use]
    pub fn at(&self, section: Entity, pos: BlockPos) -> Option<(Entity, &GeneratedBlockEntity)> {
        self.sections.get(section).ok()?.iter().find_map(|&entity| {
            let BlockEntity(entry) = self.entities.get(entity).ok()?;
            (entry.position() == pos).then_some((entity, entry))
        })
    }
}

pub fn spawn_block_entities(
    mut commands: Commands,
    section: Entity,
    entries: impl IntoIterator<Item = GeneratedBlockEntity>,
) {
    for entry in entries {
        commands.spawn((BlockEntityInSection(section), BlockEntity(entry)));
    }
}

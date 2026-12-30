use bevy_derive::Deref;
use bevy_ecs::prelude::{Commands, Component, Entity, Query};
use bevy_ecs::system::SystemParam;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_entity::SavedBlockEntity;

#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = SectionBlockEntities)]
pub struct BlockEntityInSection(pub Entity);

#[derive(Component, Debug, Default, Deref)]
#[relationship_target(relationship = BlockEntityInSection, linked_spawn)]
pub struct SectionBlockEntities(Vec<Entity>);

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable)]
pub struct BlockEntity(pub SavedBlockEntity);

#[derive(SystemParam)]
pub struct BlockEntities<'w, 's> {
    sections: Query<'w, 's, &'static SectionBlockEntities>,
    entities: Query<'w, 's, &'static BlockEntity>,
}

impl BlockEntities<'_, '_> {
    #[must_use]
    pub fn at(&self, section: Entity, pos: BlockPos) -> Option<(Entity, &SavedBlockEntity)> {
        self.in_section(section)
            .find(|(_, entry)| entry.position() == Some(pos))
    }

    pub fn in_section(&self, section: Entity) -> impl Iterator<Item = (Entity, &SavedBlockEntity)> {
        let held = self.sections.get(section).ok();
        (held.into_iter().flat_map(|held| held.iter())).filter_map(|&entity| {
            let BlockEntity(entry) = self.entities.get(entity).ok()?;
            Some((entity, entry))
        })
    }

    #[must_use]
    pub fn get(&self, entity: Entity) -> Option<&SavedBlockEntity> {
        self.entities
            .get(entity)
            .ok()
            .map(|BlockEntity(entry)| entry)
    }
}

pub fn spawn_block_entities(
    mut commands: Commands,
    section: Entity,
    entries: impl IntoIterator<Item = SavedBlockEntity>,
) {
    for entry in entries {
        commands.spawn((BlockEntityInSection(section), BlockEntity(entry)));
    }
}

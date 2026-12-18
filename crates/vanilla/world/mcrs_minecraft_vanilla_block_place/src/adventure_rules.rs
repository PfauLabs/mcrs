use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Query, Res, SystemParam};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_section::{
    BlockEntity, BlockEntityPos, SectionBlockEntities, SectionIndex,
};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use crate::can_place_on::CanPlaceOn;

#[derive(SystemParam)]
pub(crate) struct AdventureRules<'w, 's> {
    registries: Option<Res<'w, CurrentRegistries>>,
    sections: Query<'w, 's, &'static SectionIndex>,
    held: Query<'w, 's, &'static SectionBlockEntities>,
    entities: Query<'w, 's, (&'static BlockEntityPos, &'static BlockEntity)>,
}

#[derive(Clone, Copy)]
pub(crate) struct Clicked {
    pub(crate) dimension: Entity,
    pub(crate) pos: BlockPos,
    pub(crate) state: BlockStateId,
    pub(crate) entity_current: bool,
}

impl AdventureRules<'_, '_> {
    pub(crate) fn allows(
        &self,
        stacks: &Stacks,
        stack: Entity,
        definitions: &BlockDefinitions,
        clicked: Clicked,
    ) -> bool {
        let Some(registries) = self.registries.as_deref() else {
            return false;
        };
        let Some(view) = stacks.view(stack) else {
            return false;
        };
        let Some(can_place_on): Option<CanPlaceOn> = view.get() else {
            return false;
        };
        can_place_on.allows(registries, definitions, clicked.state, || {
            self.block_entity(clicked)
        })
    }

    fn block_entity(&self, clicked: Clicked) -> Option<NbtCompound> {
        if !clicked.entity_current {
            return None;
        }
        self.saved_block_entity(clicked.dimension, clicked.pos)
    }

    pub(crate) fn saved_block_entity(
        &self,
        dimension: Entity,
        pos: BlockPos,
    ) -> Option<NbtCompound> {
        let section = self
            .sections
            .get(dimension)
            .ok()?
            .get(SectionPos::from(pos))?;
        let held = self.held.get(section).ok()?;
        let entity = held.iter().find_map(|&entity| {
            let (at, block_entity) = self.entities.get(entity).ok()?;
            (at.0 == pos).then_some(block_entity)
        })?;
        let mut data = mcrs_minecraft_nbt_serde::to_nbt_compound(&entity.0).ok()?;
        if data.get("components").is_none() {
            data.put_component("components", NbtCompound::new());
        }
        Some(data)
    }
}

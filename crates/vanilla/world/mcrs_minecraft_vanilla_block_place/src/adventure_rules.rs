use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Query, Res, SystemParam};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_section::{BlockEntities, SectionIndex};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_location_predicate::{CanPlaceOn, any_predicate_matches, bake_held_predicates};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

#[derive(SystemParam)]
pub(crate) struct AdventureRules<'w, 's> {
    registries: Option<Res<'w, CurrentRegistries>>,
    sections: Query<'w, 's, &'static SectionIndex>,
    block_entities: BlockEntities<'w, 's>,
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
        any_predicate_matches(
            bake_held_predicates(can_place_on.0, registries, definitions),
            clicked.state,
            || self.block_entity(clicked),
        )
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
        let (_, block_entity) = self.block_entities.at(section, pos)?;
        let mut data = mcrs_minecraft_nbt_serde::to_nbt_compound(block_entity).ok()?;
        if data.get("components").is_none() {
            data.put_component("components", NbtCompound::new());
        }
        Some(data)
    }
}

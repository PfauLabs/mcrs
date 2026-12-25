use std::borrow::Cow;

use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Res};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Local;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::{GeneratedBlockEntity, JigsawFront};
use mcrs_minecraft_core::BlockStateNumber;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_section::{BlockEntities, DimensionViewMut, spawn_block_entities};
use mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockUpdate, ClientboundSectionBlocksUpdate,
};
use mcrs_minecraft_simulation::BlockWrite;
use mcrs_minecraft_volume::{BlockVolume, SectionBlocks};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};
use rustc_hash::FxHashMap;

use mcrs_minecraft_engine_bus::{ColumnAudience, ColumnChange, PacketPayload};
use mcrs_minecraft_engine_column_streams::{ColumnStreams, block_entity_update};

#[derive(Resource, Default)]
pub struct BroadcastMarks {
    sections: FxHashMap<SectionPos, Vec<BlockPos>>,
    order: Vec<SectionPos>,
}

impl BroadcastMarks {
    pub fn mark(&mut self, pos: BlockPos) {
        let section = SectionPos::from(pos);
        let marks = self.sections.entry(section).or_insert_with(|| {
            self.order.push(section);
            Vec::new()
        });
        if !marks.contains(&pos) {
            marks.push(pos);
        }
    }

    pub fn broadcast<V: BlockVolume>(
        &mut self,
        blocks: &V,
        streams: Option<&ColumnStreams>,
        audience: ColumnAudience,
        block_entity_data: impl Fn(BlockPos, BlockStateId) -> Option<PacketPayload>,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        for section in self.order.drain(..) {
            let Some(marks) = self.sections.remove(&section) else {
                continue;
            };
            let column = ColumnPos::from(section);
            if !streams.is_some_and(|streams| streams.is_subscribed(column)) {
                continue;
            }
            let Ok(states) = blocks.section(section) else {
                continue;
            };
            changes.write(ColumnChange {
                column,
                payload: block_payload(section, &states, &marks),
                audience,
            });
            changes.write_batch(
                marks
                    .iter()
                    .filter_map(|&pos| block_entity_data(pos, states.get(LocalPos::from(pos))))
                    .map(|payload| ColumnChange {
                        column,
                        payload,
                        audience,
                    }),
            );
        }
    }
}

pub(crate) struct StepBlockEntities<'a> {
    pub(crate) view: &'a DimensionViewMut<'a>,
    pub(crate) block_entities: &'a BlockEntities<'a, 'a>,
    pub(crate) blocks: &'a Blocks,
    pub(crate) writes: &'a [BlockWrite],
}

impl StepBlockEntities<'_> {
    pub(crate) fn update(&self, pos: BlockPos, state: BlockStateId) -> Option<PacketPayload> {
        if !has_block_entity(self.blocks, state) {
            return None;
        }
        let section = self.view.section_entity(SectionPos::from(pos))?;
        let block_entity = match self.block_entities.at(section, pos) {
            Some((_, kept)) if !self.replaces(pos) => Cow::Borrowed(kept),
            _ => Cow::Owned(fresh_block_entity(self.blocks, state, pos)?),
        };
        match block_entity_update(&block_entity, state, self.blocks) {
            Ok(update) => update.map(PacketPayload::BlockEntityData),
            Err(error) => {
                tracing::warn!(%error, %pos, "encoding a block entity update");
                None
            }
        }
    }

    fn replaces(&self, pos: BlockPos) -> bool {
        self.writes
            .iter()
            .any(|write| write.pos == pos && replaces_block(self.blocks, write.old, write.new))
    }
}

fn has_block_entity(blocks: &Blocks, state: BlockStateId) -> bool {
    blocks
        .owner(state)
        .is_some_and(|block| block.block_entity.is_some())
}

fn replaces_block(blocks: &Blocks, old: BlockStateId, new: BlockStateId) -> bool {
    blocks.block_index(old) != blocks.block_index(new)
}

fn fresh_block_entity(
    blocks: &Blocks,
    state: BlockStateId,
    pos: BlockPos,
) -> Option<GeneratedBlockEntity> {
    let block = blocks.owner(state)?;
    let kind = block.block_entity?;
    let front = match block.value_of(state, "orientation") {
        Some(PropertyValue::Str(orientation)) => JigsawFront::of_orientation(orientation),
        _ => JigsawFront::default(),
    };
    match GeneratedBlockEntity::placed(kind, pos, front) {
        Ok(block_entity) => block_entity,
        Err(error) => {
            tracing::error!(%error, %pos, ?kind, "a block entity has no default form");
            None
        }
    }
}

fn block_payload<S: SectionBlocks>(
    section: SectionPos,
    states: &S,
    marked: &[BlockPos],
) -> PacketPayload {
    let state_at = |pos: BlockPos| states.get(LocalPos::from(pos)).number();
    if let [pos] = *marked {
        return PacketPayload::BlockUpdate(ClientboundBlockUpdate {
            block_pos: pos,
            block_state_id: BlockStateNumber(state_at(pos)),
        });
    }
    let entries: Vec<ChunkBlockUpdateEntry> = marked
        .iter()
        .map(|&pos| {
            let local = LocalPos::from(pos);
            ChunkBlockUpdateEntry::new()
                .with_off_x(local.x())
                .with_off_y(local.y())
                .with_off_z(local.z())
                .with_block_state(state_at(pos))
        })
        .collect();
    PacketPayload::SectionBlocksUpdate(ClientboundSectionBlocksUpdate {
        chunk_pos: section,
        blocks: Cow::Owned(entries),
    })
}

pub fn follow_placed_blocks(
    mut placed: MessageReader<BlockPlaced>,
    block_entities: BlockEntities,
    blocks: Option<Res<Blocks>>,
    mut missing: Local<FxHashMap<BlockPos, BlockPlaced>>,
    mut commands: Commands,
) {
    let Some(blocks) = blocks else {
        placed.clear();
        return;
    };
    for placed in placed.read() {
        let replaced = replaces_block(&blocks, placed.old_state, placed.new_state);
        let needs_one = has_block_entity(&blocks, placed.new_state);
        if !replaced && !needs_one {
            continue;
        }
        let existing = block_entities.at(placed.chunk, placed.block_pos);
        if replaced && let Some((entity, _)) = existing {
            commands.entity(entity).try_despawn();
        }
        if !needs_one {
            missing.remove(&placed.block_pos);
        } else if replaced || existing.is_none() {
            missing.insert(placed.block_pos, *placed);
        }
    }
    for (pos, placed) in missing.drain() {
        spawn_block_entities(
            commands.reborrow(),
            placed.chunk,
            fresh_block_entity(&blocks, placed.new_state, pos),
        );
    }
}

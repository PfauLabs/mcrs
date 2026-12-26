use std::borrow::Cow;

use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Res};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_section::{BlockEntities, DimensionViewMut};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockUpdate, ClientboundSectionBlocksUpdate,
};
use mcrs_minecraft_simulation::BlockWrite;
use mcrs_minecraft_volume::{BlockVolume, SectionBlocks};
use mcrs_minecraft_wire::BlockStateNumber;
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
    pub(crate) names: Option<RegistryNames<'a>>,
}

impl StepBlockEntities<'_> {
    pub(crate) fn update(&self, pos: BlockPos, state: BlockStateId) -> Option<PacketPayload> {
        let section = self.view.section_entity(SectionPos::from(pos))?;
        let (_, block_entity) = self.block_entities.at(section, pos)?;
        let replaced = self
            .writes
            .iter()
            .any(|write| write.pos == pos && replaces_block(self.blocks, write.old, write.new));
        if replaced {
            return None;
        }
        match block_entity_update(block_entity, state, self.blocks, self.names.as_ref()) {
            Ok(update) => update.map(PacketPayload::BlockEntityData),
            Err(error) => {
                tracing::warn!(%error, %pos, "encoding a block entity update");
                None
            }
        }
    }
}

fn replaces_block(blocks: &Blocks, old: BlockStateId, new: BlockStateId) -> bool {
    blocks.block_index(old) != blocks.block_index(new)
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

pub fn remove_replaced_block_entities(
    mut placed: MessageReader<BlockPlaced>,
    block_entities: BlockEntities,
    blocks: Option<Res<Blocks>>,
    mut commands: Commands,
) {
    let Some(blocks) = blocks else {
        placed.clear();
        return;
    };
    for placed in placed.read() {
        if !replaces_block(&blocks, placed.old_state, placed.new_state) {
            continue;
        }
        if let Some((entity, _)) = block_entities.at(placed.chunk, placed.block_pos) {
            commands.entity(entity).try_despawn();
        }
    }
}

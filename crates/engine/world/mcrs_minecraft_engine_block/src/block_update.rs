use std::borrow::Cow;

use bevy_ecs::message::MessageWriter;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_section::{BlockEntities, DimensionViewMut};
use mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockUpdate, ClientboundSectionBlocksUpdate,
};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_simulation::BlockWrite;
use mcrs_minecraft_volume::{BlockVolume, SectionBlocks};
use mcrs_minecraft_wire::BlockStateNumber;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};
use rustc_hash::FxHashMap;

use mcrs_minecraft_engine_bus::{ColumnAudience, ColumnChange, PacketPayload};
use mcrs_minecraft_engine_column_streams::{ColumnStreams, block_entity_update};

const SECTION_BLOCKS: usize = 4096;

#[derive(Default)]
struct SectionMarks {
    sections: FxHashMap<SectionPos, Vec<BlockPos>>,
    order: Vec<SectionPos>,
}

impl SectionMarks {
    fn marks_of(&mut self, section: SectionPos) -> &mut Vec<BlockPos> {
        self.sections.entry(section).or_insert_with(|| {
            self.order.push(section);
            Vec::new()
        })
    }

    fn mark(&mut self, pos: BlockPos) {
        let marks = self.marks_of(SectionPos::from(pos));
        marks.push(pos);
        bound(marks);
    }

    fn copy_from(&mut self, other: &Self) {
        for (section, added) in other.in_order() {
            let marks = self.marks_of(section);
            marks.extend_from_slice(added);
            bound(marks);
        }
    }

    fn in_order(&self) -> impl Iterator<Item = (SectionPos, &Vec<BlockPos>)> {
        (self.order.iter()).filter_map(|&section| Some((section, self.sections.get(&section)?)))
    }

    fn take(&mut self, other: &mut Self) {
        self.copy_from(other);
        other.sections.clear();
        other.order.clear();
    }

    fn broadcast<V: BlockVolume>(
        &mut self,
        blocks: &V,
        streams: Option<&ColumnStreams>,
        audience: ColumnAudience,
        entities: &StepBlockEntities,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        for section in self.order.drain(..) {
            let Some(mut marks) = self.sections.remove(&section) else {
                continue;
            };
            let column = ColumnPos::from(section);
            if !streams.is_some_and(|streams| streams.is_subscribed(column)) {
                continue;
            }
            let Ok(states) = blocks.section(section) else {
                continue;
            };
            sort_unique(&mut marks);
            changes.write(ColumnChange {
                column,
                payload: block_payload(section, &states, &marks),
                audience,
            });
            changes.write_batch(
                marks
                    .iter()
                    .filter_map(|&pos| entities.update(pos, states.get(LocalPos::from(pos))))
                    .map(|payload| ColumnChange {
                        column,
                        payload,
                        audience,
                    }),
            );
        }
    }
}

fn sort_unique(marks: &mut Vec<BlockPos>) {
    marks.sort_unstable_by_key(|&pos| LocalPos::from(pos).index());
    marks.dedup();
}

fn bound(marks: &mut Vec<BlockPos>) {
    if marks.len() >= SECTION_BLOCKS.saturating_mul(2) {
        sort_unique(marks);
    }
}

#[derive(Resource, Default)]
pub(crate) struct BroadcastMarks {
    held: SectionMarks,
    clients: SectionMarks,
    silent: SectionMarks,
}

impl BroadcastMarks {
    pub(crate) fn mark_writes(&mut self, writes: &[BlockWrite]) {
        for write in writes {
            if write.flags.contains(BlockUpdateFlags::CLIENTS) {
                self.clients.mark(write.pos);
            } else {
                self.silent.mark(write.pos);
            }
        }
    }

    pub(crate) fn send_to_everyone(
        &mut self,
        entities: &StepBlockEntities,
        streams: Option<&ColumnStreams>,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        self.held.take(&mut self.clients);
        let audience = ColumnAudience::Everyone;
        (self.held).broadcast(entities.view, streams, audience, entities, changes);
    }

    pub(crate) fn send_to_newcomers(
        &mut self,
        entities: &StepBlockEntities,
        streams: Option<&ColumnStreams>,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        self.silent.copy_from(&self.clients);
        self.held.take(&mut self.clients);
        let audience = ColumnAudience::Newcomers;
        (self.silent).broadcast(entities.view, streams, audience, entities, changes);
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
        let section = self.view.section_entity(SectionPos::from(pos))?;
        let (_, block_entity) = self.block_entities.at(section, pos)?;
        let replaced = self
            .writes
            .iter()
            .any(|write| write.pos == pos && replaces_block(self.blocks, write.old, write.new));
        if replaced {
            return None;
        }
        match block_entity_update(block_entity, state, self.blocks) {
            Ok(update) => update.map(PacketPayload::BlockEntityData),
            Err(error) => {
                tracing::warn!(%error, %pos, "encoding a block entity update");
                None
            }
        }
    }
}

pub(crate) fn replaces_block(blocks: &Blocks, old: BlockStateId, new: BlockStateId) -> bool {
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

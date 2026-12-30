use std::borrow::Cow;
use std::mem;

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
const SPARE_BUFFERS: usize = 1024;
const SPARE_CAPACITY: usize = 64;

#[derive(Default)]
struct SectionMarks {
    sections: FxHashMap<SectionPos, Vec<BlockPos>>,
    order: Vec<SectionPos>,
}

impl SectionMarks {
    fn marks_of(
        &mut self,
        section: SectionPos,
        spare: &mut Vec<Vec<BlockPos>>,
    ) -> &mut Vec<BlockPos> {
        self.sections.entry(section).or_insert_with(|| {
            self.order.push(section);
            spare.pop().unwrap_or_default()
        })
    }

    fn mark(&mut self, pos: BlockPos, spare: &mut Vec<Vec<BlockPos>>) {
        let marks = self.marks_of(SectionPos::from(pos), spare);
        marks.push(pos);
        bound(marks);
    }

    fn copy_from(&mut self, other: &Self, spare: &mut Vec<Vec<BlockPos>>) {
        for (section, added) in other.in_order() {
            let marks = self.marks_of(section, spare);
            marks.extend_from_slice(added);
            bound(marks);
        }
    }

    fn in_order(&self) -> impl Iterator<Item = (SectionPos, &Vec<BlockPos>)> {
        (self.order.iter()).filter_map(|&section| Some((section, self.sections.get(&section)?)))
    }

    fn take(&mut self, other: &mut Self, spare: &mut Vec<Vec<BlockPos>>) {
        if self.order.is_empty() {
            mem::swap(self, other);
            return;
        }
        self.copy_from(other, spare);
        for (_, marks) in other.sections.drain() {
            recycle(spare, marks);
        }
        other.order.clear();
    }

    fn broadcast<V: BlockVolume>(
        &mut self,
        blocks: &V,
        streams: Option<&ColumnStreams>,
        audience: ColumnAudience,
        entities: &StepBlockEntities,
        changes: &mut MessageWriter<ColumnChange>,
        spare: &mut Vec<Vec<BlockPos>>,
    ) {
        for section in self.order.drain(..) {
            let Some(mut marks) = self.sections.remove(&section) else {
                continue;
            };
            let column = ColumnPos::from(section);
            if streams.is_some_and(|streams| streams.is_subscribed(column))
                && let Ok(states) = blocks.section(section)
            {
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
            recycle(spare, marks);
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

fn recycle(spare: &mut Vec<Vec<BlockPos>>, mut marks: Vec<BlockPos>) {
    if spare.len() < SPARE_BUFFERS && marks.capacity() <= SPARE_CAPACITY {
        marks.clear();
        spare.push(marks);
    }
}

#[derive(Resource, Default)]
pub(crate) struct BroadcastMarks {
    held: SectionMarks,
    clients: SectionMarks,
    silent: SectionMarks,
    spare: Vec<Vec<BlockPos>>,
}

impl BroadcastMarks {
    pub(crate) fn mark_writes(&mut self, writes: &[BlockWrite]) {
        for write in writes {
            if write.flags.contains(BlockUpdateFlags::CLIENTS) {
                self.clients.mark(write.pos, &mut self.spare);
            } else {
                self.silent.mark(write.pos, &mut self.spare);
            }
        }
    }

    pub(crate) fn send_to_everyone(
        &mut self,
        entities: &StepBlockEntities,
        streams: Option<&ColumnStreams>,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        self.held.take(&mut self.clients, &mut self.spare);
        let audience = ColumnAudience::Everyone;
        let spare = &mut self.spare;
        (self.held).broadcast(entities.view, streams, audience, entities, changes, spare);
    }

    pub(crate) fn send_to_newcomers(
        &mut self,
        entities: &StepBlockEntities,
        streams: Option<&ColumnStreams>,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        self.silent.copy_from(&self.clients, &mut self.spare);
        self.held.take(&mut self.clients, &mut self.spare);
        let audience = ColumnAudience::Newcomers;
        let spare = &mut self.spare;
        (self.silent).broadcast(entities.view, streams, audience, entities, changes, spare);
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
        block_entity_update(block_entity, state, self.blocks).map(PacketPayload::BlockEntityData)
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

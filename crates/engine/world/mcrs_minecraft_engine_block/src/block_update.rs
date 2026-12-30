use std::borrow::Cow;
use std::mem;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_block::block_entity_groups::BlockEntityGroups;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_columns::RawBlockEntities;
use mcrs_minecraft_engine_section::{BlockEntities, DimensionViewMut};
use mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockEntityData, ClientboundBlockUpdate, ClientboundSectionBlocksUpdate,
};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_simulation::BlockWrite;
use mcrs_minecraft_volume::{BlockVolume, SectionBlocks};
use mcrs_minecraft_wire::BlockStateNumber;
use mcrs_voxel::{BlockPos, ColumnPos, LocalPos, SectionPos};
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
        scratch: &mut Scratch,
    ) {
        let mut knows_replaced = false;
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
                let join = &mut scratch.join;
                let updates = join.updates(entities, section, &states, &marks, &mut knows_replaced);
                changes.write_batch(updates.map(|update| ColumnChange {
                    column,
                    payload: PacketPayload::BlockEntityData(update),
                    audience,
                }));
            }
            recycle(&mut scratch.spare, marks);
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

#[derive(Default)]
struct BlockEntityJoin {
    replaced: Vec<BlockPos>,
    found: Vec<Option<Entity>>,
}

impl BlockEntityJoin {
    fn updates<'a, S: SectionBlocks>(
        &'a mut self,
        entities: &'a StepBlockEntities,
        section: SectionPos,
        states: &'a S,
        marks: &'a [BlockPos],
        knows_replaced: &mut bool,
    ) -> impl Iterator<Item = ClientboundBlockEntityData> + 'a {
        match entities.view.section_entity(section) {
            Some(section) => find(entities.block_entities, section, marks, &mut self.found),
            None => self.found.clear(),
        }
        if !*knows_replaced && self.found.iter().any(Option::is_some) {
            self.collect_replaced(entities);
            *knows_replaced = true;
        }
        let join = &*self;
        (marks.iter().zip(&join.found)).filter_map(move |(&pos, &found)| {
            let block_entity = entities.block_entities.get(found?)?;
            if join.is_replaced(pos) {
                return None;
            }
            let state = states.get(LocalPos::from(pos));
            block_entity_update(block_entity, state, entities.blocks)
        })
    }

    fn collect_replaced(&mut self, entities: &StepBlockEntities) {
        let (groups, blocks) = (entities.groups, entities.blocks);
        self.replaced.clear();
        self.replaced.extend(
            (entities.writes.iter())
                .filter(|write| !groups.keeps_block_entity(blocks, write.old, write.new))
                .map(|write| write.pos),
        );
        self.replaced.sort_unstable_by_key(|&pos| by_section(pos));
        self.replaced.dedup();
    }

    fn is_replaced(&self, pos: BlockPos) -> bool {
        (self.replaced)
            .binary_search_by_key(&by_section(pos), |&replaced| by_section(replaced))
            .is_ok()
    }
}

fn by_section(pos: BlockPos) -> ([i32; 3], usize) {
    let section = SectionPos::from(pos);
    (section.to_array(), LocalPos::from(pos).index())
}

fn find(
    block_entities: &BlockEntities,
    section: Entity,
    sorted: &[BlockPos],
    found: &mut Vec<Option<Entity>>,
) {
    found.clear();
    found.resize(sorted.len(), None);
    let mut missing = sorted.len();
    for (entity, block_entity) in block_entities.in_section(section) {
        let Some(pos) = block_entity.position() else {
            continue;
        };
        let index = LocalPos::from(pos).index();
        let Ok(slot) = sorted.binary_search_by_key(&index, |&pos| LocalPos::from(pos).index())
        else {
            continue;
        };
        if sorted.get(slot) == Some(&pos)
            && let Some(first @ None) = found.get_mut(slot)
        {
            *first = Some(entity);
            missing = missing.saturating_sub(1);
            if missing == 0 {
                break;
            }
        }
    }
}

#[derive(Default)]
struct Scratch {
    spare: Vec<Vec<BlockPos>>,
    join: BlockEntityJoin,
}

#[derive(Resource, Default)]
pub(crate) struct BroadcastMarks {
    held: SectionMarks,
    clients: SectionMarks,
    silent: SectionMarks,
    scratch: Scratch,
}

impl BroadcastMarks {
    pub(crate) fn mark_writes(&mut self, writes: &[BlockWrite]) {
        for write in writes {
            if write.flags.contains(BlockUpdateFlags::CLIENTS) {
                self.clients.mark(write.pos, &mut self.scratch.spare);
            } else {
                self.silent.mark(write.pos, &mut self.scratch.spare);
            }
        }
    }

    pub(crate) fn remove_replaced(
        &mut self,
        entities: &StepBlockEntities,
        commands: &mut Commands,
        kept: &mut Query<&'static mut RawBlockEntities>,
    ) {
        let join = &mut self.scratch.join;
        join.collect_replaced(entities);
        let same_section =
            |&a: &BlockPos, &b: &BlockPos| SectionPos::from(a) == SectionPos::from(b);
        for positions in join.replaced.chunk_by(same_section) {
            let section = positions.first().map(|&pos| SectionPos::from(pos));
            let Some(section) = section.and_then(|pos| entities.view.section_entity(pos)) else {
                continue;
            };
            find(entities.block_entities, section, positions, &mut join.found);
            for &entity in join.found.iter().flatten() {
                commands.entity(entity).try_despawn();
            }
            let replaced = |pos: Option<BlockPos>| pos.is_some_and(|pos| join.is_replaced(pos));
            if let Ok(mut kept) = kept.get_mut(section)
                && kept.0.iter().any(|entry| replaced(entry.position()))
            {
                kept.0.retain(|entry| !replaced(entry.position()));
            }
        }
    }

    pub(crate) fn send_to_everyone(
        &mut self,
        entities: &StepBlockEntities,
        streams: Option<&ColumnStreams>,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        self.held.take(&mut self.clients, &mut self.scratch.spare);
        let audience = ColumnAudience::Everyone;
        let scratch = &mut self.scratch;
        (self.held).broadcast(entities.view, streams, audience, entities, changes, scratch);
    }

    pub(crate) fn send_to_newcomers(
        &mut self,
        entities: &StepBlockEntities,
        streams: Option<&ColumnStreams>,
        changes: &mut MessageWriter<ColumnChange>,
    ) {
        self.silent
            .copy_from(&self.clients, &mut self.scratch.spare);
        self.held.take(&mut self.clients, &mut self.scratch.spare);
        let audience = ColumnAudience::Newcomers;
        let scratch = &mut self.scratch;
        (self.silent).broadcast(entities.view, streams, audience, entities, changes, scratch);
    }
}

pub(crate) struct StepBlockEntities<'a> {
    pub(crate) view: &'a DimensionViewMut<'a>,
    pub(crate) block_entities: &'a BlockEntities<'a, 'a>,
    pub(crate) blocks: &'a Blocks,
    pub(crate) groups: &'a BlockEntityGroups,
    pub(crate) writes: &'a [BlockWrite],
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

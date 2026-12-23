use std::borrow::Cow;
use std::collections::hash_map::Entry;

use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Query, Res};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::BlockStateNumber;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_section::{BlockEntityPos, SectionBlockEntities};
use mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockUpdate, ClientboundSectionBlocksUpdate,
};
use mcrs_minecraft_volume::{BlockVolume, SectionBlocks};
use mcrs_voxel::{BlockPos, ColumnPos, LocalPos, SectionPos};
use rustc_hash::FxHashMap;

use mcrs_minecraft_engine_bus::{ColumnChange, PacketPayload};
use mcrs_minecraft_engine_column_streams::ColumnStreams;

const SEEN_WORDS: usize = LocalPos::COUNT / 64;
const MAX_POOLED_SECTIONS: usize = 64;

struct ManyMarks {
    positions: Vec<LocalPos>,
    seen: [u64; SEEN_WORDS],
}

impl ManyMarks {
    fn insert(&mut self, local: LocalPos) {
        let idx = local.index();
        let Some(word) = self.seen.get_mut(idx >> 6) else {
            return;
        };
        let bit = 1u64 << (idx & 63);
        if (*word & bit) == 0 {
            *word |= bit;
            self.positions.push(local);
        }
    }

    fn reset(&mut self) {
        for &local in &self.positions {
            if let Some(word) = self.seen.get_mut(local.index() >> 6) {
                *word = 0;
            }
        }
        self.positions.clear();
    }
}

enum SectionMarks {
    Single(BlockPos),
    Many(usize),
}

#[derive(Resource, Default)]
pub struct BroadcastMarks {
    sections: FxHashMap<SectionPos, SectionMarks>,
    order: Vec<SectionPos>,
    many: Vec<ManyMarks>,
    active_many: usize,
}

impl BroadcastMarks {
    pub fn mark(&mut self, pos: BlockPos) {
        let section = SectionPos::from(pos);
        match self.sections.entry(section) {
            Entry::Vacant(entry) => {
                self.order.push(section);
                entry.insert(SectionMarks::Single(pos));
            }
            Entry::Occupied(mut entry) => match entry.get_mut() {
                SectionMarks::Single(first) if *first == pos => {}
                SectionMarks::Single(first) => {
                    let first = *first;
                    let slot = self.active_many;
                    self.active_many += 1;
                    if slot == self.many.len() {
                        self.many.push(ManyMarks {
                            positions: Vec::new(),
                            seen: [0; SEEN_WORDS],
                        });
                    }
                    if let Some(many) = self.many.get_mut(slot) {
                        many.insert(LocalPos::from(first));
                        many.insert(LocalPos::from(pos));
                    }
                    entry.insert(SectionMarks::Many(slot));
                }
                SectionMarks::Many(slot) => {
                    if let Some(many) = self.many.get_mut(*slot) {
                        many.insert(LocalPos::from(pos));
                    }
                }
            },
        }
    }

    pub fn broadcast<V: BlockVolume>(
        &mut self,
        blocks: &V,
        streams: Option<&ColumnStreams>,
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
            let payload = match marks {
                SectionMarks::Single(pos) => PacketPayload::BlockUpdate(ClientboundBlockUpdate {
                    block_pos: pos,
                    block_state_id: BlockStateNumber(states.get(LocalPos::from(pos)).number()),
                }),
                SectionMarks::Many(slot) => {
                    let Some(many) = self.many.get(slot) else {
                        continue;
                    };
                    let entries: Vec<ChunkBlockUpdateEntry> = many
                        .positions
                        .iter()
                        .map(|&local| {
                            ChunkBlockUpdateEntry::new()
                                .with_off_x(local.x())
                                .with_off_y(local.y())
                                .with_off_z(local.z())
                                .with_block_state(states.get(local).number())
                        })
                        .collect();
                    PacketPayload::SectionBlocksUpdate(ClientboundSectionBlocksUpdate {
                        chunk_pos: section,
                        blocks: Cow::Owned(entries),
                    })
                }
            };
            changes.write(ColumnChange {
                column,
                payload,
                except: None,
            });
        }
        for many in self.many.iter_mut().take(self.active_many) {
            many.reset();
        }
        self.active_many = 0;
        self.many.truncate(MAX_POOLED_SECTIONS);
    }
}

pub fn remove_replaced_block_entities(
    mut placed: MessageReader<BlockPlaced>,
    sections: Query<&SectionBlockEntities>,
    positions: Query<&BlockEntityPos>,
    blocks: Option<Res<Blocks>>,
    mut commands: Commands,
) {
    let Some(blocks) = blocks else {
        placed.clear();
        return;
    };
    for placed in placed.read() {
        if blocks.block_index(placed.old_state) == blocks.block_index(placed.new_state) {
            continue;
        }
        let Ok(held) = sections.get(placed.chunk) else {
            continue;
        };
        for &entity in held.iter() {
            if positions
                .get(entity)
                .is_ok_and(|at| at.0 == placed.block_pos)
            {
                commands.entity(entity).despawn();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::App;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::SystemState;
    use mcrs_minecraft_volume::{Access, Unavailable, Volume};
    use mcrs_voxel::{BlockStateId, BoundingBox};

    struct StubSection;

    impl SectionBlocks for StubSection {
        fn get(&self, at: LocalPos) -> BlockStateId {
            BlockStateId::checked(at.index() as u16 + 1, LocalPos::COUNT + 1)
                .unwrap_or(BlockStateId::AIR)
        }
    }

    struct StubVolume;

    impl Volume for StubVolume {
        fn bounds(&self) -> BoundingBox {
            BoundingBox::from_corners(BlockPos::new(-64, -64, -64), BlockPos::new(63, 63, 63))
        }

        fn access(&self, _section: SectionPos) -> Access {
            Access::Read
        }
    }

    impl BlockVolume for StubVolume {
        type Section<'a> = StubSection;

        fn section(&self, _at: SectionPos) -> Result<Self::Section<'_>, Unavailable> {
            Ok(StubSection)
        }
    }

    fn expected_entry(local: LocalPos) -> ChunkBlockUpdateEntry {
        ChunkBlockUpdateEntry::new()
            .with_off_x(local.x())
            .with_off_y(local.y())
            .with_off_z(local.z())
            .with_block_state(local.index() as u16 + 1)
    }

    fn broadcast_marks(
        marks: &mut BroadcastMarks,
        columns: impl IntoIterator<Item = ColumnPos>,
    ) -> Vec<PacketPayload> {
        let mut app = App::new();
        app.add_message::<ColumnChange>();
        let streams = ColumnStreams::subscribed_to(columns);
        let mut writer_state = SystemState::<MessageWriter<ColumnChange>>::new(app.world_mut());
        {
            let mut writer = writer_state
                .get_mut(app.world_mut())
                .expect("ColumnChange messages registered");
            marks.broadcast(&StubVolume, Some(&streams), &mut writer);
        }
        let messages = app.world().resource::<Messages<ColumnChange>>();
        messages
            .get_cursor()
            .read(messages)
            .map(|change| change.payload.clone())
            .collect()
    }

    #[test]
    fn single_block_mark_repeated_emits_one_block_update() {
        let pos = BlockPos::new(3, 7, 11);
        let mut marks = BroadcastMarks::default();
        marks.mark(pos);
        marks.mark(pos);
        let payloads = broadcast_marks(&mut marks, [ColumnPos::from(pos)]);
        assert_eq!(payloads.len(), 1);
        match &payloads[0] {
            PacketPayload::BlockUpdate(update) => {
                assert_eq!(update.block_pos, pos);
                assert_eq!(
                    update.block_state_id,
                    BlockStateNumber(LocalPos::from(pos).index() as u16 + 1)
                );
            }
            other => panic!("expected BlockUpdate, got {other:?}"),
        }
        assert!(broadcast_marks(&mut marks, [ColumnPos::from(pos)]).is_empty());
    }

    #[test]
    fn multi_block_marks_with_duplicates_preserve_first_write_order() {
        let positions = [
            BlockPos::new(-1, -1, -1),
            BlockPos::new(-16, -16, -16),
            BlockPos::new(-5, -10, -2),
            BlockPos::new(-1, -1, -1),
            BlockPos::new(-5, -10, -2),
            BlockPos::new(-2, -1, -16),
        ];
        let expected = [positions[0], positions[1], positions[2], positions[5]];
        let mut marks = BroadcastMarks::default();
        for pos in positions {
            marks.mark(pos);
        }
        let section = SectionPos::from(positions[0]);
        let payloads = broadcast_marks(&mut marks, [ColumnPos::from(section)]);
        assert_eq!(payloads.len(), 1);
        match &payloads[0] {
            PacketPayload::SectionBlocksUpdate(update) => {
                assert_eq!(update.chunk_pos, section);
                let want: Vec<ChunkBlockUpdateEntry> = expected
                    .into_iter()
                    .map(|pos| expected_entry(LocalPos::from(pos)))
                    .collect();
                assert_eq!(update.blocks.as_ref(), want.as_slice());
            }
            other => panic!("expected SectionBlocksUpdate, got {other:?}"),
        }
    }

    #[test]
    fn full_section_marked_twice_emits_4096_unique_entries_in_first_write_order() {
        let section = SectionPos::new(2, 1, -3);
        let locals: Vec<LocalPos> = (0..LocalPos::COUNT)
            .rev()
            .map(LocalPos::from_index)
            .collect();
        let mut marks = BroadcastMarks::default();
        for _ in 0..2 {
            for &local in &locals {
                marks.mark(section.block_at(local));
            }
        }
        let payloads = broadcast_marks(&mut marks, [ColumnPos::from(section)]);
        assert_eq!(payloads.len(), 1);
        match &payloads[0] {
            PacketPayload::SectionBlocksUpdate(update) => {
                assert_eq!(update.chunk_pos, section);
                let want: Vec<ChunkBlockUpdateEntry> =
                    locals.iter().copied().map(expected_entry).collect();
                assert_eq!(update.blocks.as_ref(), want.as_slice());
            }
            other => panic!("expected SectionBlocksUpdate, got {other:?}"),
        }
        assert!(marks.sections.is_empty());
        assert!(marks.order.is_empty());
        assert_eq!(marks.active_many, 0);
    }

    #[test]
    fn multi_section_unsubscribed_drain_and_pool_reuse_across_ticks() {
        let sec_b = SectionPos::new(1, 0, -1);
        let sec_unsub = SectionPos::new(2, 0, 0);
        let sec_a = SectionPos::new(-1, 0, 2);
        let local_1 = LocalPos::from_index(3);
        let local_2 = LocalPos::from_index(130);
        let local_3 = LocalPos::from_index(4000);
        let mut marks = BroadcastMarks::default();
        for local in [local_1, local_2] {
            for section in [sec_b, sec_unsub, sec_a] {
                marks.mark(section.block_at(local));
            }
        }
        marks.mark(sec_b.block_at(local_1));
        marks.mark(sec_unsub.block_at(local_3));

        let payloads =
            broadcast_marks(&mut marks, [ColumnPos::from(sec_a), ColumnPos::from(sec_b)]);
        let want_12 = [expected_entry(local_1), expected_entry(local_2)];
        assert_eq!(payloads.len(), 2);
        for (payload, expected_section) in payloads.iter().zip([sec_b, sec_a]) {
            match payload {
                PacketPayload::SectionBlocksUpdate(update) => {
                    assert_eq!(update.chunk_pos, expected_section);
                    assert_eq!(update.blocks.as_ref(), want_12.as_slice());
                }
                other => panic!("expected SectionBlocksUpdate, got {other:?}"),
            }
        }
        assert!(marks.sections.is_empty());
        assert!(marks.order.is_empty());
        assert_eq!(marks.active_many, 0);
        assert_eq!(marks.many.len(), 3);
        let pooled_ptr = marks.many[0].positions.as_ptr();
        for many in &marks.many {
            assert!(many.positions.is_empty());
            assert_eq!(many.seen, [0; SEEN_WORDS]);
        }

        for local in [local_3, local_1] {
            marks.mark(sec_unsub.block_at(local));
        }
        for local in [local_2, local_3] {
            marks.mark(sec_a.block_at(local));
        }
        assert_eq!(marks.many.len(), 3);
        assert_eq!(marks.many[0].positions.as_ptr(), pooled_ptr);

        let payloads = broadcast_marks(
            &mut marks,
            [ColumnPos::from(sec_unsub), ColumnPos::from(sec_a)],
        );
        assert_eq!(payloads.len(), 2);
        for (payload, (expected_section, want)) in payloads.iter().zip([
            (
                sec_unsub,
                [expected_entry(local_3), expected_entry(local_1)],
            ),
            (sec_a, [expected_entry(local_2), expected_entry(local_3)]),
        ]) {
            match payload {
                PacketPayload::SectionBlocksUpdate(update) => {
                    assert_eq!(update.chunk_pos, expected_section);
                    assert_eq!(update.blocks.as_ref(), want.as_slice());
                }
                other => panic!("expected SectionBlocksUpdate, got {other:?}"),
            }
        }
        assert!(marks.sections.is_empty());
        assert!(marks.order.is_empty());
        assert_eq!(marks.active_many, 0);

        for i in 0..(MAX_POOLED_SECTIONS + 2) {
            let section = SectionPos::new(
                (i % 8) as i32 - 4,
                ((i / 8) % 8) as i32 - 4,
                (i / 64) as i32,
            );
            marks.mark(section.block_at(local_1));
            marks.mark(section.block_at(local_2));
        }
        assert!(broadcast_marks(&mut marks, []).is_empty());
        assert_eq!(marks.active_many, 0);
        assert_eq!(marks.many.len(), MAX_POOLED_SECTIONS);
    }
}

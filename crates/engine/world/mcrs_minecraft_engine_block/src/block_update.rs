use std::borrow::Cow;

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

use mcrs_minecraft_engine_bus::{ColumnAudience, ColumnChange, PacketPayload};
use mcrs_minecraft_engine_column_streams::ColumnStreams;

#[derive(Resource, Default)]
pub struct BroadcastMarks {
    sections: FxHashMap<SectionPos, SectionMarks>,
    order: Vec<SectionPos>,
}

#[derive(Default)]
struct SectionMarks {
    everyone: Vec<BlockPos>,
    newcomers: Vec<BlockPos>,
}

impl BroadcastMarks {
    pub fn mark(&mut self, pos: BlockPos) {
        let marks = self.section(pos);
        marks.newcomers.retain(|marked| *marked != pos);
        if !marks.everyone.contains(&pos) {
            marks.everyone.push(pos);
        }
    }

    pub fn mark_for_newcomers(&mut self, pos: BlockPos) {
        let marks = self.section(pos);
        if !marks.everyone.contains(&pos) && !marks.newcomers.contains(&pos) {
            marks.newcomers.push(pos);
        }
    }

    fn section(&mut self, pos: BlockPos) -> &mut SectionMarks {
        let section = SectionPos::from(pos);
        self.sections.entry(section).or_insert_with(|| {
            self.order.push(section);
            SectionMarks::default()
        })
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
            changes.write_batch(
                [
                    (marks.everyone, ColumnAudience::Everyone),
                    (marks.newcomers, ColumnAudience::Newcomers),
                ]
                .into_iter()
                .filter_map(|(marked, audience)| {
                    Some(ColumnChange {
                        column,
                        payload: block_payload(section, &states, &marked)?,
                        audience,
                    })
                }),
            );
        }
    }
}

fn block_payload<S: SectionBlocks>(
    section: SectionPos,
    states: &S,
    marked: &[BlockPos],
) -> Option<PacketPayload> {
    let state_at = |pos: BlockPos| states.get(LocalPos::from(pos)).number();
    match *marked {
        [] => None,
        [pos] => Some(PacketPayload::BlockUpdate(ClientboundBlockUpdate {
            block_pos: pos,
            block_state_id: BlockStateNumber(state_at(pos)),
        })),
        _ => {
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
            Some(PacketPayload::SectionBlocksUpdate(
                ClientboundSectionBlocksUpdate {
                    chunk_pos: section,
                    blocks: Cow::Owned(entries),
                },
            ))
        }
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

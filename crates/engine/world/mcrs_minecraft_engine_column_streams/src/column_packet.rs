use std::borrow::Cow;

use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SurfaceHeightmap,
};
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_protocol::{Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::chunk::{
    ChunkData, ChunkDataBlockEntity, LightChunk, encode_section,
};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLevelChunkWithLight;
use mcrs_minecraft_protocol_clientbound::section::direct_bits;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_volume::{PaletteBuffer, SectionBlocks};
use mcrs_minecraft_volume_paletted::PalettedSection;
use mcrs_voxel::{BlockStateId, ColumnPos};
use tracing::warn;

use crate::light_codec::{build_fullbright_light_data, build_stored_light_data};
use mcrs_minecraft_anvil::StoredColumn;

#[derive(Clone, Copy)]
pub(crate) struct DirectBits {
    block: u32,
    biome: u32,
}

impl DirectBits {
    pub(crate) fn of(blocks: &Blocks, registries: &CurrentRegistries) -> Self {
        Self {
            block: direct_bits(blocks.state_count()),
            biome: direct_bits(
                registries
                    .registry::<BiomeFile>()
                    .map_or(0, mcrs_minecraft_registries::Registry::len),
            ),
        }
    }
}

const WIRE_LIGHT_ARRAY_BYTES: usize = size_of::<LightChunk>() + 3;

const PACKET_SLACK_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoredLight {
    Kept { has_sky_light: bool },
    Fullbright,
}

pub(crate) fn encode_stored_column(
    column: ColumnPos,
    stored: &StoredColumn,
    direct_bits: DirectBits,
    light: StoredLight,
) -> Option<Bytes> {
    let mut data = Vec::with_capacity(16 * 1024);
    for section in &stored.sections {
        let non_air = PalettedSection(&section.blocks.0.0)
            .palette(&mut PaletteBuffer::default())
            .count(|state| state != BlockStateId::AIR);
        if let Err(err) = encode_section(
            non_air,
            0,
            &section.blocks.0.0,
            &section.biomes.0,
            direct_bits.block,
            direct_bits.biome,
            &mut data,
        ) {
            warn!(
                %err,
                col_x = column.x,
                col_z = column.z,
                "encoding a chunk section for the wire"
            );
            return None;
        }
    }
    let block_entities: Vec<ChunkDataBlockEntity<'static>> = stored
        .block_entities
        .iter()
        .filter_map(|entry| match packet_entry(entry) {
            Ok(entry) => Some(entry),
            Err(err) => {
                warn!(%err, "encoding a block entity for the wire");
                None
            }
        })
        .collect();
    let light_data = match light {
        StoredLight::Kept { has_sky_light } => build_stored_light_data(stored, has_sky_light),
        StoredLight::Fullbright => build_fullbright_light_data(stored.sections.len() + 2),
    };
    let ColumnHeightmapSet {
        surface,
        motion,
        no_leaves,
        ..
    } = &stored.heightmaps;
    let heightmaps = client_heightmaps(surface, motion, no_leaves);
    let light_arrays = light_data.sky_light_arrays.len() + light_data.block_light_arrays.len();
    let mut packet = BytesMut::with_capacity(
        data.len() + light_arrays * WIRE_LIGHT_ARRAY_BYTES + PACKET_SLACK_BYTES,
    );
    let encoded = ClientboundLevelChunkWithLight {
        pos: column,
        chunk_data: ChunkData {
            heightmaps: heightmaps
                .into_iter()
                .map(|(kind, longs)| (kind, Cow::Owned(longs)))
                .collect(),
            data: &data,
            block_entities: Cow::Owned(block_entities),
        },
        light_data,
    }
    .encode_with_id((&mut packet).writer());
    if let Err(err) = encoded {
        warn!(
            %err,
            col_x = column.x,
            col_z = column.z,
            "encoding a column for the wire"
        );
        return None;
    }
    Some(packet.freeze())
}

pub fn packet_entry(
    entry: &GeneratedBlockEntity,
) -> Result<ChunkDataBlockEntity<'static>, mcrs_minecraft_nbt::Error> {
    let pos = entry.position();
    Ok(ChunkDataBlockEntity {
        packed_xz: (((pos.x & 15) << 4) | (pos.z & 15)) as i8,
        y: pos.y as i16,
        kind: entry.kind(),
        data: Cow::Owned(to_nbt_compound(entry)?),
    })
}

const WORLD_SURFACE: i32 = 1;

const MOTION_BLOCKING: i32 = 4;

const MOTION_BLOCKING_NO_LEAVES: i32 = 5;

fn client_heightmaps(
    surface: &SurfaceHeightmap,
    motion: &MotionHeightmap,
    no_leaves: &NoLeavesHeightmap,
) -> Vec<(VarInt, Vec<u64>)> {
    vec![
        (VarInt(WORLD_SURFACE), surface.0.raw_longs().to_vec()),
        (VarInt(MOTION_BLOCKING), motion.0.raw_longs().to_vec()),
        (
            VarInt(MOTION_BLOCKING_NO_LEAVES),
            no_leaves.0.raw_longs().to_vec(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_chunk::ColumnHeights;

    use super::*;

    #[test]
    fn the_chunk_packet_carries_the_three_client_heightmaps() {
        use mcrs_minecraft_protocol::{Decode, Encode};
        use mcrs_minecraft_protocol_clientbound::chunk::ChunkData;
        use std::borrow::Cow;

        let mut surface = SurfaceHeightmap(ColumnHeights::new(
            core::num::NonZeroU32::new(384).unwrap(),
            -64,
        ));
        let motion = MotionHeightmap(ColumnHeights::new(
            core::num::NonZeroU32::new(384).unwrap(),
            -64,
        ));
        let no_leaves = NoLeavesHeightmap(ColumnHeights::new(
            core::num::NonZeroU32::new(384).unwrap(),
            -64,
        ));
        surface.0.set(3, 5, 70);

        let maps = client_heightmaps(&surface, &motion, &no_leaves);
        assert_eq!(
            maps.iter().map(|(kind, _)| kind.0).collect::<Vec<_>>(),
            vec![1, 4, 5],
            "WORLD_SURFACE, MOTION_BLOCKING, MOTION_BLOCKING_NO_LEAVES"
        );
        for (_, data) in &maps {
            assert_eq!(data.len(), 37);
        }

        let mut bytes = Vec::new();
        ChunkData {
            heightmaps: maps
                .iter()
                .map(|(kind, data)| (*kind, Cow::Borrowed(data.as_slice())))
                .collect(),
            data: &[],
            block_entities: Cow::Borrowed(&[]),
        }
        .encode(&mut bytes)
        .expect("the chunk packet encodes");

        let decoded = ChunkData::decode(&mut bytes.as_slice()).expect("and decodes");
        assert_eq!(decoded.heightmaps.len(), 3);
        assert_eq!(decoded.heightmaps[0].0.0, 1);
        assert_eq!(&*decoded.heightmaps[0].1, surface.0.raw_longs());
        assert_eq!(surface.0.get(3, 5), 70);
    }
}

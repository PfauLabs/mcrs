use std::borrow::Cow;

use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::{BlockStateFlags, Blocks};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SurfaceHeightmap,
};
use mcrs_minecraft_protocol::{CompressionThreshold, PackedPacket, Packet, PacketEncoder, VarInt};
use mcrs_minecraft_protocol_clientbound::chunk::{
    CellKind, ChunkData, ChunkDataBlockEntity, LightChunk, SectionDirectBits, encode_section,
};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLevelChunkWithLight;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_voxel::{BlockStateId, ColumnPos};
use tracing::warn;

use crate::block_entity_packet::packet_entry;
use crate::light_codec::{build_fullbright_light_data, build_stored_light_data};
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;

pub(crate) fn section_direct_bits(
    blocks: &Blocks,
    registries: &CurrentRegistries,
) -> SectionDirectBits {
    SectionDirectBits::of_block_states_and_biomes(
        blocks.state_count(),
        registries
            .registry::<BiomeFile>()
            .map_or(0, mcrs_minecraft_registries::Registry::len),
    )
}

fn cell_kind(blocks: &Blocks, state: BlockStateId) -> CellKind {
    let data = blocks.state(state);
    if data.fluid.is_some() {
        CellKind::WithFluid
    } else if data.flags.contains(BlockStateFlags::IS_AIR) {
        CellKind::Air
    } else {
        CellKind::Block
    }
}

const SECTION_DATA_BYTES: usize = 16 * 1024;

const WIRE_LIGHT_ARRAY_BYTES: usize = size_of::<LightChunk>() + 3;

const PACKET_SLACK_BYTES: usize = 4 * 1024;

#[derive(Default)]
pub(crate) struct ColumnEncoder {
    sections: Vec<u8>,
    packet: Vec<u8>,
    frames: PacketEncoder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoredLight {
    Kept { has_sky_light: bool },
    Fullbright,
}

#[derive(Clone, Copy)]
pub(crate) struct ColumnWire<'a> {
    pub(crate) direct_bits: SectionDirectBits,
    pub(crate) blocks: &'a Blocks,
    pub(crate) light: StoredLight,
    pub(crate) names: Option<&'a RegistryNames<'a>>,
    pub(crate) compression: CompressionThreshold,
}

pub(crate) fn encode_stored_column(
    column: ColumnPos,
    stored: &StoredColumn,
    wire: ColumnWire<'_>,
    encoder: &mut ColumnEncoder,
) -> Option<PackedPacket> {
    let ColumnWire {
        direct_bits,
        blocks,
        light,
        names,
        compression,
    } = wire;
    let ColumnEncoder {
        sections,
        packet,
        frames,
    } = encoder;
    sections.clear();
    sections.reserve(SECTION_DATA_BYTES);
    for section in &stored.sections {
        if let Err(err) = encode_section(
            &section.blocks.0.0,
            &section.biomes.0,
            direct_bits,
            |state| cell_kind(blocks, state),
            &mut *sections,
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
        .filter_map(|entry| {
            let state = stored
                .block_state(column, entry.position())
                .unwrap_or(BlockStateId::AIR);
            match packet_entry(entry, state, blocks, names) {
                Ok(entry) => Some(entry),
                Err(err) => {
                    warn!(%err, "encoding a block entity for the wire");
                    None
                }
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
    packet.clear();
    let light_arrays = light_data.sky_light_arrays.len() + light_data.block_light_arrays.len();
    packet.reserve(sections.len() + light_arrays * WIRE_LIGHT_ARRAY_BYTES + PACKET_SLACK_BYTES);
    let encoded = ClientboundLevelChunkWithLight {
        pos: column,
        chunk_data: ChunkData {
            heightmaps,
            data: sections,
            block_entities: Cow::Owned(block_entities),
        },
        light_data,
    }
    .encode_with_id(&mut *packet);
    if let Err(err) = encoded {
        warn!(
            %err,
            col_x = column.x,
            col_z = column.z,
            "encoding a column for the wire"
        );
        return None;
    }
    PackedPacket::pack(packet, compression, frames)
        .inspect_err(|err| {
            warn!(
                %err,
                col_x = column.x,
                col_z = column.z,
                "packing a column for the wire"
            );
        })
        .ok()
}

const WORLD_SURFACE: i32 = 1;

const MOTION_BLOCKING: i32 = 4;

const MOTION_BLOCKING_NO_LEAVES: i32 = 5;

fn client_heightmaps<'a>(
    surface: &'a SurfaceHeightmap,
    motion: &'a MotionHeightmap,
    no_leaves: &'a NoLeavesHeightmap,
) -> Vec<(VarInt, Cow<'a, [u64]>)> {
    vec![
        (VarInt(WORLD_SURFACE), Cow::Borrowed(surface.0.raw_longs())),
        (VarInt(MOTION_BLOCKING), Cow::Borrowed(motion.0.raw_longs())),
        (
            VarInt(MOTION_BLOCKING_NO_LEAVES),
            Cow::Borrowed(no_leaves.0.raw_longs()),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_anvil::StoredSection;
    use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
    use mcrs_minecraft_chunk::{
        ChunkBlocks, ColumnHeights, PalettedContainer, SectionKind, VoxelId, decode_container,
        section,
    };
    use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
    use mcrs_minecraft_engine_section::SectionStates;
    use mcrs_minecraft_protocol::{Decode, PacketUnpacker};
    use mcrs_minecraft_registry_fixtures::{block_state, test_registries};
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::LocalPos;

    use super::*;

    #[test]
    fn the_chunk_packet_carries_the_three_client_heightmaps() {
        use mcrs_minecraft_protocol::Encode;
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
            heightmaps: maps,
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

    #[test]
    fn a_section_carries_the_counts_of_its_blocks_and_its_fluids() {
        let mut cells = vec![BlockStateId::AIR; LocalPos::COUNT];
        cells[..3].fill(block_state("minecraft:water", &[]));
        cells[3..5].fill(block_state(
            "minecraft:oak_slab",
            &[("waterlogged", "true")],
        ));
        cells[5..10].fill(block_state("minecraft:cave_air", &[]));
        cells[10..17].fill(block_state("minecraft:stone", &[]));
        let mut stored = StoredColumn::new(
            ChunkStatus::Full,
            0,
            ColumnHeightmapSet::new(ColumnLayout::new(0, 2).expect("a column extent")),
        );
        let only_water = vec![block_state("minecraft:water", &[]); LocalPos::COUNT];
        for cells in [&cells, &only_water] {
            stored.sections.push(StoredSection::new(
                ChunkBlocks::new(SectionStates::from_cells(cells).expect("one state per cell")),
                BiomePalette::default(),
                None,
                None,
            ));
        }
        let blocks = mcrs_minecraft_registry_fixtures::blocks();
        let registries = CurrentRegistries::new(test_registries().clone());

        let direct_bits = section_direct_bits(blocks, &registries);

        let packet = encode_stored_column(
            ColumnPos::new(0, 0),
            &stored,
            ColumnWire {
                direct_bits,
                blocks,
                light: StoredLight::Fullbright,
                names: None,
                compression: CompressionThreshold(0),
            },
            &mut ColumnEncoder::default(),
        )
        .expect("the column encodes");

        let mut unpacker = PacketUnpacker::default();
        let mut body = packet.unpack(&mut unpacker).expect("the packet unpacks");
        VarInt::decode(&mut body).expect("the packet id");
        let decoded = ClientboundLevelChunkWithLight::decode(&mut body).expect("the packet body");
        let mut data = decoded.chunk_data.data;
        for counts in [[12, 5], [4096, 4096]] {
            assert_eq!(<[u16; 2]>::decode(&mut data).expect("the counts"), counts);
            let _: PalettedContainer<VoxelId, { section::Blocks::SIZE }> =
                decode_container(&mut data, direct_bits.blocks).expect("the blocks");
            let _: PalettedContainer<u8, { section::Biomes::SIZE }> =
                decode_container(&mut data, direct_bits.biomes).expect("the biomes");
        }
    }
}

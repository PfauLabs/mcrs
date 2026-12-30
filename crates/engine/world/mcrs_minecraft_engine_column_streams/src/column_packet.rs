use std::borrow::Cow;

use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::{BlockStateFlags, Blocks};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SurfaceHeightmap,
};
use mcrs_minecraft_protocol::bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::{Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::chunk::{
    CellKind, ChunkData, ChunkDataBlockEntity, LightChunk, LightData, SectionDirectBits,
    encode_section,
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

pub(crate) const SECTION_DATA_BYTES: usize = 16 * 1024;

const WIRE_LIGHT_ARRAY_BYTES: usize = size_of::<LightChunk>() + 3;

const PACKET_SLACK_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnlitColumn {
    Dark,
    Fullbright,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StoredLight {
    pub(crate) has_sky_light: bool,
    pub(crate) unlit: UnlitColumn,
}

impl StoredLight {
    fn data(self, stored: &StoredColumn) -> LightData<'static> {
        if self.unlit == UnlitColumn::Fullbright && !stored.is_lit() {
            build_fullbright_light_data(stored.sections.len() + 2)
        } else {
            build_stored_light_data(stored, self.has_sky_light)
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ColumnWire<'a> {
    pub(crate) direct_bits: SectionDirectBits,
    pub(crate) blocks: &'a Blocks,
    pub(crate) light: StoredLight,
    pub(crate) names: Option<&'a RegistryNames<'a>>,
}

fn chunk_entries(
    column: ColumnPos,
    stored: &StoredColumn,
    blocks: &Blocks,
    names: Option<&RegistryNames<'_>>,
) -> Vec<ChunkDataBlockEntity<'static>> {
    let entries = || stored.block_entities.iter();
    let valid = entries().filter(|entry| !entry.is_opaque());
    let kept = entries().filter(|entry| entry.is_opaque());
    let mut sent: Vec<ChunkDataBlockEntity<'static>> = Vec::new();
    for entry in valid.chain(kept) {
        let Some(pos) = entry.position() else {
            continue;
        };
        let Some(packet) = stored
            .block_state(column, pos)
            .and_then(|state| packet_entry(entry, state, blocks, names))
        else {
            continue;
        };
        let given = |other: &ChunkDataBlockEntity| {
            (other.packed_xz, other.y) == (packet.packed_xz, packet.y)
        };
        if !(entry.is_opaque() && sent.iter().any(given)) {
            sent.push(packet);
        }
    }
    sent
}

pub(crate) fn encode_stored_column(
    column: ColumnPos,
    stored: &StoredColumn,
    wire: ColumnWire<'_>,
    sections: &mut Vec<u8>,
) -> Option<Bytes> {
    let ColumnWire {
        direct_bits,
        blocks,
        light,
        names,
    } = wire;
    sections.clear();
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
    let block_entities = chunk_entries(column, stored, blocks, names);
    let light_data = light.data(stored);
    let ColumnHeightmapSet {
        surface,
        motion,
        no_leaves,
        ..
    } = &stored.heightmaps;
    let heightmaps = client_heightmaps(surface, motion, no_leaves);
    let light_arrays = light_data.sky_light_arrays.len() + light_data.block_light_arrays.len();
    let mut packet = BytesMut::with_capacity(
        sections.len() + light_arrays * WIRE_LIGHT_ARRAY_BYTES + PACKET_SLACK_BYTES,
    );
    let encoded = ClientboundLevelChunkWithLight {
        pos: column,
        chunk_data: ChunkData {
            heightmaps,
            data: sections,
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
    use mcrs_minecraft_block_entity::{JigsawFront, SavedBlockEntity};
    use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
    use mcrs_minecraft_chunk::{
        BlockLight, ChunkBlocks, ColumnHeights, LightStorage, PalettedContainer, SectionKind,
        SkyLight, VoxelId, decode_container, section,
    };
    use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
    use mcrs_minecraft_engine_section::SectionStates;
    use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
    use mcrs_minecraft_protocol::Decode;
    use mcrs_minecraft_protocol_clientbound::light_codec::{RowLight, unpack_light_data};
    use mcrs_minecraft_registry_fixtures::{block_state, test_registries};
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::LocalPos;

    use super::*;

    fn two_row_column() -> StoredColumn {
        StoredColumn::new(
            ChunkStatus::Full,
            0,
            ColumnHeightmapSet::new(ColumnLayout::new(0, 2).expect("a column extent")),
        )
    }

    fn decoded(packet: &[u8]) -> ClientboundLevelChunkWithLight<'_> {
        let mut body = packet;
        VarInt::decode(&mut body).expect("the packet id");
        ClientboundLevelChunkWithLight::decode(&mut body).expect("the packet body")
    }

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
    fn a_column_carries_its_saved_light_and_full_bright_only_when_it_holds_none() {
        const EMPTY: RowLight = RowLight::Empty;
        const BLOCK: RowLight = RowLight::Filled(&LightChunk([0x33; 2048]));
        const SKY: RowLight = RowLight::Filled(&LightChunk([0x77; 2048]));
        const FULL: RowLight = RowLight::Filled(&LightChunk([0xff; 2048]));
        struct Case {
            stored: &'static str,
            has_sky_light: bool,
            sections: [[Option<u8>; 2]; 2],
            with_engine: [[RowLight<'static>; 2]; 4],
            without_engine: [[RowLight<'static>; 2]; 4],
        }
        let saved = [[EMPTY, EMPTY], [EMPTY, BLOCK], [SKY, BLOCK], [FULL, EMPTY]];
        let partly = [
            [EMPTY, EMPTY],
            [EMPTY, BLOCK],
            [EMPTY, EMPTY],
            [FULL, EMPTY],
        ];
        let no_sky = [
            [EMPTY, EMPTY],
            [EMPTY, BLOCK],
            [EMPTY, BLOCK],
            [EMPTY, EMPTY],
        ];
        let cases = [
            Case {
                stored: "saved light",
                has_sky_light: true,
                sections: [[Some(0), Some(3)], [Some(7), Some(3)]],
                with_engine: saved,
                without_engine: saved,
            },
            Case {
                stored: "light in one section",
                has_sky_light: true,
                sections: [[None, Some(3)], [None, None]],
                with_engine: partly,
                without_engine: partly,
            },
            Case {
                stored: "saved light, no sky light in the dimension",
                has_sky_light: false,
                sections: [[Some(7), Some(3)], [None, Some(3)]],
                with_engine: no_sky,
                without_engine: no_sky,
            },
            Case {
                stored: "no light",
                has_sky_light: true,
                sections: [[None; 2]; 2],
                with_engine: [[EMPTY; 2], [EMPTY; 2], [EMPTY; 2], [FULL, EMPTY]],
                without_engine: [[FULL, EMPTY]; 4],
            },
        ];
        let blocks = mcrs_minecraft_registry_fixtures::blocks();
        let registries = CurrentRegistries::new(test_registries().clone());
        for case in cases {
            let mut stored = two_row_column();
            stored.sections = case
                .sections
                .map(|[sky, block]| {
                    StoredSection::new(
                        ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR)),
                        BiomePalette::default(),
                        block.map(|level| BlockLight(LightStorage::Uniform(level))),
                        sky.map(|level| SkyLight(LightStorage::Uniform(level))),
                    )
                })
                .into();
            for (unlit, expected) in [
                (UnlitColumn::Dark, case.with_engine),
                (UnlitColumn::Fullbright, case.without_engine),
            ] {
                let packet = encode_stored_column(
                    ColumnPos::new(0, 0),
                    &stored,
                    ColumnWire {
                        direct_bits: section_direct_bits(blocks, &registries),
                        blocks,
                        light: StoredLight {
                            has_sky_light: case.has_sky_light,
                            unlit,
                        },
                        names: None,
                    },
                    &mut Vec::new(),
                )
                .expect("the column encodes");
                let light = unpack_light_data(decoded(&packet).light_data, expected.len())
                    .expect("the light of each row");
                assert!(
                    light.rows().eq(expected),
                    "{}, an unlit column is {unlit:?}",
                    case.stored
                );
            }
        }
    }

    #[test]
    fn a_position_has_one_chunk_entry_and_the_valid_block_entity_gives_it() {
        let entry = |kind: &str, x: i32| {
            let mut compound = NbtCompound::new();
            compound.put_string("id", kind.to_owned());
            compound.put_int("x", x);
            compound.put_int("y", 0);
            compound.put_int("z", 0);
            SavedBlockEntity::read(compound, |_| JigsawFront::default()).entity
        };
        let kept = |x| {
            let mut compound = entry("minecraft:sign", x).saved().clone();
            compound.put_string("id", "test:unknown".to_owned());
            SavedBlockEntity::Kept(compound)
        };
        let mut cells = vec![BlockStateId::AIR; LocalPos::COUNT];
        cells[..3].fill(block_state("minecraft:oak_sign", &[]));
        let mut stored = two_row_column();
        stored.sections = vec![StoredSection::new(
            ChunkBlocks::new(SectionStates::from_cells(&cells).expect("one state per cell")),
            BiomePalette::default(),
            None,
            None,
        )];
        stored.block_entities = vec![
            kept(0),
            entry("minecraft:sign", 0),
            kept(1),
            kept(1),
            entry("minecraft:sign", 2),
        ];

        let sent = chunk_entries(
            ColumnPos::new(0, 0),
            &stored,
            mcrs_minecraft_registry_fixtures::blocks(),
            None,
        );

        assert_eq!(
            sent.iter()
                .map(|entry| (entry.packed_xz, entry.data.child_tags.is_empty()))
                .collect::<Vec<_>>(),
            [(0x00, false), (0x20, false), (0x10, true)]
        );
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
        let mut stored = two_row_column();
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
                light: StoredLight {
                    has_sky_light: true,
                    unlit: UnlitColumn::Fullbright,
                },
                names: None,
            },
            &mut Vec::new(),
        )
        .expect("the column encodes");

        let mut data = decoded(&packet).chunk_data.data;
        for counts in [[12, 5], [4096, 4096]] {
            assert_eq!(<[u16; 2]>::decode(&mut data).expect("the counts"), counts);
            let _: PalettedContainer<VoxelId, { section::Blocks::SIZE }> =
                decode_container(&mut data, direct_bits.blocks).expect("the blocks");
            let _: PalettedContainer<u8, { section::Biomes::SIZE }> =
                decode_container(&mut data, direct_bits.biomes).expect("the biomes");
        }
    }
}

use std::borrow::Cow;
use std::hint::black_box;

use anyhow::{Context, ensure};
use criterion::{BatchSize, Criterion};
use glam::DVec3;
use mcrs_minecraft_chunk::section::{Biomes, Blocks};
use mcrs_minecraft_chunk::{PalettedContainer, SectionKind, VoxelId};
use mcrs_minecraft_nbt_serde::encode_wire;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::PacketHead;
use mcrs_minecraft_protocol::{CompressionThreshold, PacketDecoder, PacketEncoder};
use mcrs_minecraft_protocol_clientbound::chunk::{
    CellKind, LightChunk, SectionDirectBits, encode_section,
};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLevelChunkWithLight, ClientboundMoveEntityPosRot, ClientboundRemoveEntities,
    ClientboundSetHealth, VecDelta,
};
use mcrs_minecraft_protocol_clientbound::{ChunkData, LightData};
use mcrs_minecraft_protocol_field::ByteAngle;
use mcrs_minecraft_text::{Color, NamedColor, RgbColor};
use mcrs_minecraft_wire::{Decode, Encode, VarInt};
use mcrs_voxel::{BlockPos, ColumnPos};

const BLOCK_STATE_COUNT: usize = 40_000;
const BIOME_REGISTRY_LEN: usize = 100;
const SECTIONS: usize = 24;
const LIGHT_SECTIONS: usize = SECTIONS + 2;
const BLOCK_LIGHT_SECTIONS: usize = 10;
const MIXED_SECTION_PALETTES: [u32; 8] = [2, 5, 12, 40, 90, 200, 600, 1500];

fn scatter(index: u32, distinct: u32) -> u32 {
    index.wrapping_mul(2_654_435_761).rotate_left(11) % distinct
}

fn blocks(distinct: u32) -> PalettedContainer<VoxelId, { Blocks::SIZE }> {
    let mut cube = Box::new([[[VoxelId::default(); Blocks::SIZE]; Blocks::SIZE]; Blocks::SIZE]);
    for (index, cell) in (0..).zip(cube.as_flattened_mut().as_flattened_mut()) {
        *cell = VoxelId(scatter(index, distinct) as u16);
    }
    PalettedContainer::from_cube(&cube)
}

fn biomes(distinct: u32) -> PalettedContainer<u8, { Biomes::SIZE }> {
    let mut cube = Box::new([[[0u8; Biomes::SIZE]; Biomes::SIZE]; Biomes::SIZE]);
    for (index, cell) in (0..).zip(cube.as_flattened_mut().as_flattened_mut()) {
        *cell = scatter(index, distinct) as u8;
    }
    PalettedContainer::from_cube(&cube)
}

fn column_blob() -> anyhow::Result<Vec<u8>> {
    let mut data = Vec::new();
    for section in 0..SECTIONS {
        let (block_palette, biome_palette) = match MIXED_SECTION_PALETTES.get(section) {
            Some(&distinct) => (distinct, 1 + section as u32 % 4),
            None => (1, 1),
        };
        encode_section(
            &blocks(block_palette),
            &biomes(biome_palette),
            SectionDirectBits::of_block_states_and_biomes(BLOCK_STATE_COUNT, BIOME_REGISTRY_LEN),
            |_| CellKind::Block,
            &mut data,
        )?;
    }
    Ok(data)
}

fn light_array(section: usize, sky: bool) -> LightChunk {
    if sky && section >= MIXED_SECTION_PALETTES.len() {
        return LightChunk([0xFF; 2048]);
    }
    LightChunk(std::array::from_fn(|byte| {
        (byte as u8).wrapping_mul(31).wrapping_add(section as u8)
    }))
}

fn light_data() -> LightData<'static> {
    LightData {
        sky_light_mask: Cow::Owned(vec![(1 << LIGHT_SECTIONS) - 1]),
        block_light_mask: Cow::Owned(vec![(1 << BLOCK_LIGHT_SECTIONS) - 1]),
        empty_sky_light_mask: Cow::Owned(vec![0]),
        empty_block_light_mask: Cow::Owned(vec![0]),
        sky_light_arrays: Cow::Owned(
            (0..LIGHT_SECTIONS)
                .map(|section| light_array(section, true))
                .collect(),
        ),
        block_light_arrays: Cow::Owned(
            (0..BLOCK_LIGHT_SECTIONS)
                .map(|section| light_array(section, false))
                .collect(),
        ),
    }
}

fn heightmaps() -> Vec<(VarInt, Cow<'static, [u64]>)> {
    (1..=2)
        .map(|kind| {
            let longs = (0..36u64)
                .map(|long| long.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(kind))
                .collect();
            (VarInt(kind as i32), Cow::Owned(longs))
        })
        .collect()
}

macro_rules! frame_cells {
    ($group:expr, $name:literal, $packet:expr) => {{
        let packet = $packet;
        for (suffix, threshold) in [("off", -1), ("256", 256)] {
            let threshold = CompressionThreshold(threshold);
            let wire = {
                let mut encoder = PacketEncoder::new();
                encoder.append_packet(&packet, threshold)?;
                BytesMut::from(encoder.framed())
            };
            let mut decoder = PacketDecoder::new();
            decoder.queue_bytes(wire.clone());
            decoder
                .try_next_packet(threshold)?
                .context(concat!($name, " does not decode as a whole frame"))?;

            $group.bench_function(format!("{}_encode_{suffix}", $name), |b| {
                b.iter(|| {
                    let mut encoder = PacketEncoder::new();
                    let encoded = encoder.append_packet(black_box(&packet), threshold).is_ok();
                    (encoded, black_box(encoder.take()))
                });
            });

            $group.bench_function(format!("{}_decode_{suffix}", $name), |b| {
                b.iter_batched(
                    || wire.clone(),
                    |input| {
                        let mut decoder = PacketDecoder::new();
                        decoder.queue_bytes(input);
                        black_box(decoder.try_next_packet(threshold))
                    },
                    BatchSize::LargeInput,
                );
            });
        }
    }};
}

macro_rules! body_cells {
    ($group:expr, $name:literal, $ty:ty, $packet:expr) => {{
        let packet: $ty = $packet;
        let mut body = Vec::new();
        packet.encode(&mut body)?;
        let mut rest = body.as_slice();
        <$ty>::decode(&mut rest)?;
        ensure!(
            rest.is_empty(),
            concat!($name, " leaves bytes of its body unread")
        );

        $group.bench_function(concat!($name, "_encode"), |b| {
            let mut out = Vec::with_capacity(body.len());
            b.iter(|| {
                out.clear();
                let result = black_box(&packet).encode(&mut out);
                black_box(&out);
                result.is_ok()
            });
        });

        $group.bench_function(concat!($name, "_decode"), |b| {
            b.iter(|| <$ty>::decode(&mut black_box(body.as_slice())));
        });
    }};
}

fn chunk_packet(blob: &[u8]) -> ClientboundLevelChunkWithLight<'_> {
    ClientboundLevelChunkWithLight {
        pos: ColumnPos { x: 11, z: -7 },
        chunk_data: ChunkData {
            heightmaps: heightmaps(),
            data: blob,
            block_entities: Cow::Borrowed(&[]),
        },
        light_data: light_data(),
    }
}

fn movement_packet() -> ClientboundMoveEntityPosRot {
    ClientboundMoveEntityPosRot {
        entity_id: VarInt(913),
        delta: VecDelta::Linear([312, -87, 1204]),
        y_rot: ByteAngle(97),
        x_rot: ByteAngle(12),
        on_ground: true,
    }
}

fn bench_body(c: &mut Criterion) -> anyhow::Result<()> {
    let blob = column_blob()?;
    let mut group = c.benchmark_group("body");

    body_cells!(
        group,
        "movement",
        ClientboundMoveEntityPosRot,
        movement_packet()
    );
    body_cells!(
        group,
        "health",
        ClientboundSetHealth,
        ClientboundSetHealth {
            health: 17.5,
            food: VarInt(18),
            saturation: 2.4,
        }
    );
    body_cells!(
        group,
        "remove_entities",
        ClientboundRemoveEntities,
        ClientboundRemoveEntities {
            entity_ids: (0..64).map(|index| VarInt(index * 521)).collect(),
        }
    );
    body_cells!(
        group,
        "chunk",
        ClientboundLevelChunkWithLight,
        chunk_packet(&blob)
    );

    group.finish();
    Ok(())
}

fn bench_codec(c: &mut Criterion) {
    let bools: Vec<bool> = (0..4096).map(|index| index % 3 == 0).collect();
    let signed: Vec<i8> = (0..=u8::MAX)
        .cycle()
        .take(4096)
        .map(u8::cast_signed)
        .collect();
    let numbers = [1u8; 128];
    let names = *b"\x02ab\x02cd\x02ef\x02gh";
    let position = DVec3::new(-12.25, 64.5, 300.75);
    let rgb = Color::Rgb(RgbColor { r: 1, g: 2, b: 3 });
    let mut group = c.benchmark_group("codec");
    let mut out = Vec::with_capacity(8192);

    group.bench_function("bool_slice_encode", |b| {
        b.iter(|| {
            out.clear();
            let result = black_box(bools.as_slice()).encode(&mut out);
            black_box(&out);
            result
        });
    });
    group.bench_function("i8_slice_encode", |b| {
        b.iter(|| {
            out.clear();
            let result = black_box(signed.as_slice()).encode(&mut out);
            black_box(&out);
            result
        });
    });
    group.bench_function("number_array_decode", |b| {
        b.iter(|| <[u16; 64]>::decode(&mut black_box(numbers.as_slice())));
    });
    group.bench_function("text_array_decode", |b| {
        b.iter(|| <[&str; 4]>::decode(&mut black_box(names.as_slice())));
    });
    group.bench_function("block_pos_floor", |b| {
        b.iter(|| BlockPos::from(black_box(position)));
    });
    for (name, color) in [
        ("named_color_encode", Color::Named(NamedColor::Gold)),
        ("rgb_color_encode", rgb),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| {
                out.clear();
                let result = encode_wire(black_box(&color), &mut out);
                black_box(&out);
                result.is_ok()
            });
        });
    }

    group.finish();
}

fn bench_frame(c: &mut Criterion) -> anyhow::Result<()> {
    let blob = column_blob()?;
    let mut group = c.benchmark_group("frame");

    frame_cells!(group, "chunk", chunk_packet(&blob));
    frame_cells!(group, "movement", movement_packet());

    for (name, field) in [("head_new_1", 18), ("head_new_3", 100_000)] {
        group.bench_function(name, |b| {
            b.iter(|| PacketHead::new(black_box(44), VarInt(black_box(field))));
        });
    }

    group.finish();
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let mut criterion = Criterion::default().configure_from_args();
    bench_frame(&mut criterion)?;
    bench_body(&mut criterion)?;
    bench_codec(&mut criterion);
    criterion.final_summary();
    Ok(())
}

use std::hint::black_box;

use anyhow::{Context, anyhow, ensure};
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, BenchmarkId, Criterion, Throughput};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{PacketFrame, Translated};
use mcrs_minecraft_protocol::nbt::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_serverbound::packet_ids::{v769, v773, v777};
use mcrs_minecraft_protocol_translation::{
    Hop, Selector, Session, TranslationBuffers, down, session_down, up,
};

#[path = "../tests/it/capture_file.rs"]
mod capture_file;

use capture_file::{Record, read_capture};

const CONFIGURATION_STATE: usize = 3;
const LOGIN_STATE: usize = 2;
const PLAY_STATE: usize = 4;
const MOB: i32 = 5;
const HOPS: [(Hop, u32); 3] = [(Hop::V776, 776), (Hop::V771, 771), (Hop::V769, 769)];
const HOVER_HOPS: [(Hop, u32); 3] = [(Hop::V777, 777), (Hop::V773, 773), (Hop::V769, 769)];
const CONTAINER_ITEMS: i32 = 9;
const CHEST_SLOTS: i8 = 27;
const CHEST_BLOCK_ENTITY: i32 = 1;
const UP_HOPS: [(Hop, u32, i32); 3] = [
    (
        Hop::V777,
        777,
        v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
    ),
    (
        Hop::V773,
        773,
        v773::play_serverbound::SET_CREATIVE_MODE_SLOT,
    ),
    (
        Hop::V769,
        769,
        v769::play_serverbound::SET_CREATIVE_MODE_SLOT,
    ),
];

fn var_int(value: i32) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out)?;
    Ok(out)
}

fn play_packet(records: &[Record], id: i32, entity: Option<i32>) -> anyhow::Result<&[u8]> {
    for record in records
        .iter()
        .filter(|record| record.clientbound && record.state == PLAY_STATE)
    {
        let mut body = record.packet.as_slice();
        if VarInt::decode(&mut body)?.0 != id {
            continue;
        }
        if match entity {
            Some(entity) => VarInt::decode(&mut body)?.0 == entity,
            None => true,
        } {
            return Ok(&record.packet);
        }
    }
    Err(anyhow!("the capture has no play packet {id}"))
}

fn system_chat() -> anyhow::Result<Vec<u8>> {
    const STRING_TAG: u8 = 8;
    let text = b"The quick brown fox jumps over the lazy dog";
    Ok([
        var_int(clientbound_v778::play_clientbound::SYSTEM_CHAT)?,
        vec![STRING_TAG],
        u16::try_from(text.len())?.to_be_bytes().to_vec(),
        text.to_vec(),
        vec![0],
    ]
    .concat())
}

fn compound(fields: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (name, value) in fields {
        compound.insert(name, value);
    }
    NbtTag::Compound(compound)
}

fn string(value: &str) -> NbtTag {
    NbtTag::from(value.to_string())
}

fn hover_text() -> NbtTag {
    let components = compound(vec![
        ("minecraft:custom_name", string("Blade of the long road")),
        ("minecraft:damage", NbtTag::Int(3)),
        ("minecraft:max_damage", NbtTag::Int(1561)),
        (
            "minecraft:enchantments",
            compound(vec![
                ("minecraft:sharpness", NbtTag::Int(3)),
                ("minecraft:unbreaking", NbtTag::Int(2)),
            ]),
        ),
        (
            "minecraft:lore",
            NbtTag::from(vec![string("first line"), string("second line")]),
        ),
        (
            "minecraft:custom_data",
            compound(vec![("owner", string("somebody"))]),
        ),
    ]);
    let hover = compound(vec![
        ("action", string("show_item")),
        ("id", string("minecraft:diamond_sword")),
        ("count", NbtTag::Int(1)),
        ("components", components),
    ]);
    compound(vec![("text", string("look")), ("hover_event", hover)])
}

fn hover_chat() -> anyhow::Result<Vec<u8>> {
    let mut packet = var_int(clientbound_v778::play_clientbound::SYSTEM_CHAT)?;
    hover_text().encode(&mut packet)?;
    packet.push(0);
    Ok(packet)
}

fn hover_container() -> anyhow::Result<Vec<u8>> {
    let custom_name = i32::from(DataComponentType::CustomName.id().number());
    let mut packet = var_int(clientbound_v778::play_clientbound::CONTAINER_SET_CONTENT)?;
    for value in [1, 0, CONTAINER_ITEMS] {
        packet.extend(var_int(value)?);
    }
    for _ in 0..CONTAINER_ITEMS {
        for value in [1, 1, 1, 0, custom_name] {
            packet.extend(var_int(value)?);
        }
        hover_text().encode(&mut packet)?;
    }
    packet.push(0);
    Ok(packet)
}

fn chest(component: (&str, NbtTag)) -> NbtTag {
    let items = (0..CHEST_SLOTS)
        .map(|slot| {
            compound(vec![
                ("Slot", NbtTag::Byte(slot)),
                ("id", string("minecraft:stone")),
                ("count", NbtTag::Int(1)),
                ("components", compound(vec![component.clone()])),
            ])
        })
        .collect::<Vec<_>>();
    compound(vec![("Items", NbtTag::from(items))])
}

fn block_entity_stack(data: &NbtTag) -> anyhow::Result<Vec<u8>> {
    let component = i32::from(DataComponentType::BlockEntityData.id().number());
    let mut stack = Vec::new();
    for value in [1, 1, 1, 0, component, CHEST_BLOCK_ENTITY] {
        stack.extend(var_int(value)?);
    }
    data.encode(&mut stack)?;
    Ok(stack)
}

fn block_entity_container(data: &NbtTag) -> anyhow::Result<Vec<u8>> {
    let mut packet = var_int(clientbound_v778::play_clientbound::CONTAINER_SET_CONTENT)?;
    for value in [1, 0, CONTAINER_ITEMS] {
        packet.extend(var_int(value)?);
    }
    for _ in 0..CONTAINER_ITEMS {
        packet.extend(block_entity_stack(data)?);
    }
    packet.push(0);
    Ok(packet)
}

fn creative_slot(
    pipeline: &mut Pipeline,
    protocol: u32,
    id: i32,
    data: &NbtTag,
) -> anyhow::Result<PacketFrame> {
    let mut slot = var_int(clientbound_v778::play_clientbound::CONTAINER_SET_SLOT)?;
    slot.extend([1, 0, 0, 5]);
    slot.extend(block_entity_stack(data)?);
    pipeline.pump(&slot)?;
    let sent = record_packets(&pipeline.sent)
        .next()
        .context("no slot")?
        .context("a cut slot")?;
    let mut rest = sent;
    VarInt::decode(&mut rest)?;
    let mut rest = rest.get(4..).context("a short slot")?;
    let mut body = vec![0, 5];
    for _ in 0..5 {
        body.extend(var_int(VarInt::decode(&mut rest)?.0)?);
    }
    if protocol != 769 {
        body.extend(var_int(i32::try_from(rest.len())?)?);
    }
    body.extend(rest);
    Ok(PacketFrame {
        id,
        body: body.into(),
    })
}

struct Pipeline {
    queue: Session,
    writer: Session,
    buffers: TranslationBuffers,
    queued: BytesMut,
    sent: BytesMut,
}

impl Pipeline {
    fn pump(&mut self, packet: &[u8]) -> anyhow::Result<usize> {
        let Self {
            queue,
            writer,
            buffers,
            queued,
            sent,
        } = self;
        queued.clear();
        sent.clear();
        let failed = |error| anyhow!("{error:?}");
        let mut passed = 0;
        match down(queue, packet, queued, buffers).map_err(failed)? {
            Translated::Unchanged => {
                if session_down(writer, packet, sent, buffers).map_err(failed)?
                    == Translated::Unchanged
                {
                    passed += packet.len();
                }
            }
            Translated::Written => {
                for packet in record_packets(queued) {
                    let packet = packet.context("a cut queued packet")?;
                    if session_down(writer, packet, sent, buffers).map_err(failed)?
                        == Translated::Unchanged
                    {
                        passed += packet.len();
                    }
                }
            }
        }
        if let Some(fact) = queue.shared.registries.writer.take() {
            writer
                .shared
                .registries
                .writer
                .receive_fact(fact)
                .map_err(failed)?;
        }
        Ok(passed + sent.len())
    }
}

fn pipeline(hop: Hop, records: &[Record]) -> anyhow::Result<Pipeline> {
    let session = Selector::default()
        .session(hop)
        .context("the hop is not compiled")?;
    let mut pipeline = Pipeline {
        queue: session.clone(),
        writer: session,
        buffers: TranslationBuffers::default(),
        queued: BytesMut::new(),
        sent: BytesMut::new(),
    };
    for record in records.iter().filter(|record| {
        record.clientbound && matches!(record.state, LOGIN_STATE | CONFIGURATION_STATE)
    }) {
        pipeline
            .pump(&record.packet)
            .with_context(|| format!("configuration of {hop:?}"))?;
    }
    for (id, entity) in [
        (clientbound_v778::play_clientbound::LOGIN, None),
        (clientbound_v778::play_clientbound::ADD_ENTITY, Some(MOB)),
    ] {
        pipeline.pump(play_packet(records, id, entity)?)?;
    }
    Ok(pipeline)
}

fn measure(
    group: &mut BenchmarkGroup<'_, WallTime>,
    records: &[Record],
    name: &str,
    packet: &[u8],
    hops: [(Hop, u32); 3],
) -> anyhow::Result<()> {
    group.throughput(Throughput::Bytes(u64::try_from(packet.len())?));
    for (hop, protocol) in hops {
        let mut pipeline = pipeline(hop, records)?;
        for _ in 0..2 {
            let delivered = pipeline
                .pump(packet)
                .with_context(|| format!("{name} to {protocol}"))?;
            ensure!(delivered > 0, "{name} to {protocol} is dropped");
        }
        group.bench_function(BenchmarkId::new(name, protocol), |b| {
            b.iter(|| black_box(pipeline.pump(black_box(packet))));
        });
    }
    Ok(())
}

fn bench_route(c: &mut Criterion) -> anyhow::Result<()> {
    let records = &read_capture()?;
    let captured = |id, entity| play_packet(records, id, entity);

    let mut group = c.benchmark_group("chunk");
    measure(
        &mut group,
        records,
        "level_chunk_with_light",
        captured(
            clientbound_v778::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            None,
        )?,
        HOPS,
    )?;
    group.finish();

    let mut group = c.benchmark_group("packet");
    let chat = system_chat()?;
    for (name, packet) in [
        (
            "set_entity_data",
            captured(
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                Some(MOB),
            )?,
        ),
        (
            "container_set_content",
            captured(
                clientbound_v778::play_clientbound::CONTAINER_SET_CONTENT,
                None,
            )?,
        ),
        ("system_chat", chat.as_slice()),
        (
            "move_entity_pos",
            captured(
                clientbound_v778::play_clientbound::MOVE_ENTITY_POS,
                Some(MOB),
            )?,
        ),
    ] {
        measure(&mut group, records, name, packet, HOPS)?;
    }
    group.finish();

    let mut group = c.benchmark_group("hover");
    for (name, packet) in [("chat", hover_chat()?), ("container", hover_container()?)] {
        measure(&mut group, records, name, &packet, HOVER_HOPS)?;
    }
    group.finish();

    let data = [
        (
            "block_entity_data",
            chest(("minecraft:damage", NbtTag::Int(3))),
        ),
        (
            "block_entity_consumable",
            chest(("minecraft:consumable", compound(Vec::new()))),
        ),
    ];
    let mut group = c.benchmark_group("nbt");
    for (name, data) in &data {
        let packet = block_entity_container(data)?;
        measure(&mut group, records, name, &packet, HOVER_HOPS)?;
    }
    group.finish();

    let mut group = c.benchmark_group("nbt_up");
    for (name, data) in &data {
        for (hop, protocol, id) in UP_HOPS {
            let mut pipeline = pipeline(hop, records)?;
            let frame = creative_slot(&mut pipeline, protocol, id, data)?;
            let mut out = Vec::new();
            up(
                &mut pipeline.writer,
                &frame,
                &mut out,
                &mut pipeline.buffers,
            )
            .map_err(|error| anyhow!("{name} from {protocol}: {error:?}"))?;
            ensure!(!out.is_empty(), "{name} from {protocol} is dropped");
            group.bench_function(BenchmarkId::new(*name, protocol), |b| {
                b.iter(|| {
                    out.clear();
                    black_box(up(
                        &mut pipeline.writer,
                        black_box(&frame),
                        &mut out,
                        &mut pipeline.buffers,
                    ))
                });
            });
        }
    }
    group.finish();
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let mut criterion = Criterion::default().configure_from_args();
    bench_route(&mut criterion)?;
    criterion.final_summary();
    Ok(())
}

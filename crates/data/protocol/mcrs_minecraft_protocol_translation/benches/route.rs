use std::hint::black_box;

use anyhow::{Context, anyhow, ensure};
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, BenchmarkId, Criterion, Throughput};
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation::{
    Hop, HopRules, Session, TranslationBuffers, down, session_down,
};
use mcrs_minecraft_protocol_translation_core::Settings;

const CAPTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/778-empty-known-packs.cap"
);
const MAGIC: &[u8] = b"MCRSCAP\x01";
const HEADER: usize = 18;
const CONFIGURATION_STATE: u8 = 3;
const LOGIN_STATE: u8 = 2;
const PLAY_STATE: u8 = 4;
const MOB: i32 = 5;
const HOPS: [(Hop, u32); 3] = [(Hop::V776, 776), (Hop::V771, 771), (Hop::V769, 769)];

struct Record {
    state: u8,
    packet: Vec<u8>,
}

fn clientbound_records() -> anyhow::Result<Vec<Record>> {
    let bytes = std::fs::read(CAPTURE).context(CAPTURE)?;
    let mut rest = bytes.strip_prefix(MAGIC).context("not a capture")?;
    let mut records = Vec::new();
    while !rest.is_empty() {
        let (head, tail) = rest
            .split_first_chunk::<HEADER>()
            .context("a cut record header")?;
        let [.., clientbound, state, _, _, _, _, a, b, c, d] = *head;
        let (packet, tail) = tail
            .split_at_checked(usize::try_from(u32::from_be_bytes([a, b, c, d]))?)
            .context("a cut record")?;
        rest = tail;
        if clientbound == 1 {
            records.push(Record {
                state,
                packet: packet.to_vec(),
            });
        }
    }
    Ok(records)
}

fn var_int(value: i32) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out)?;
    Ok(out)
}

fn play_packet(records: &[Record], id: i32, entity: Option<i32>) -> anyhow::Result<&[u8]> {
    for record in records.iter().filter(|record| record.state == PLAY_STATE) {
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

struct Pipeline {
    route: &'static [HopRules],
    queue: Session,
    writer: Session,
    buffers: TranslationBuffers,
    queued: BytesMut,
    sent: BytesMut,
}

impl Pipeline {
    fn pump(&mut self, packet: &[u8]) -> anyhow::Result<usize> {
        let Self {
            route,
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
        match down(route, queue, packet, queued, buffers).map_err(failed)? {
            Translated::Unchanged => {
                if session_down(route, writer, packet, sent, buffers).map_err(failed)?
                    == Translated::Unchanged
                {
                    passed += packet.len();
                }
            }
            Translated::Written => {
                let mut rest = &queued[..];
                while let Some((length, tail)) = rest.split_first_chunk::<4>() {
                    let (packet, tail) = tail
                        .split_at_checked(usize::try_from(u32::from_be_bytes(*length))?)
                        .context("a cut queued packet")?;
                    rest = tail;
                    if session_down(route, writer, packet, sent, buffers).map_err(failed)?
                        == Translated::Unchanged
                    {
                        passed += packet.len();
                    }
                }
            }
        }
        Ok(passed + sent.len())
    }
}

fn pipeline(hop: Hop, records: &[Record]) -> anyhow::Result<Pipeline> {
    let session = hop
        .session(Settings::default())
        .context("the hop is not compiled")?;
    let mut pipeline = Pipeline {
        route: hop.route(),
        queue: session.clone(),
        writer: session,
        buffers: TranslationBuffers::default(),
        queued: BytesMut::new(),
        sent: BytesMut::new(),
    };
    for record in records
        .iter()
        .filter(|record| matches!(record.state, LOGIN_STATE | CONFIGURATION_STATE))
    {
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
) -> anyhow::Result<()> {
    group.throughput(Throughput::Bytes(u64::try_from(packet.len())?));
    for (hop, protocol) in HOPS {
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
    let records = clientbound_records()?;
    let captured = |id, entity| play_packet(&records, id, entity);

    let mut group = c.benchmark_group("chunk");
    measure(
        &mut group,
        &records,
        "level_chunk_with_light",
        captured(
            clientbound_v778::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            None,
        )?,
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
        measure(&mut group, &records, name, packet)?;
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

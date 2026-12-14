use std::num::NonZeroU32;

use bytes::Bytes;
use mcrs_engine_muxer::{Muxer, TileRadius, View};
use mcrs_engine_tile_delta::{
    BlobKind, EntityEvent, Hold, ReplicationCodec, SubjectEvent, Tier, TileBlob, TileDelta,
    TileDeltas, ViewerBytes, ViewerId,
};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_test_alloc::{CountingAllocator, allocations};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct SilentCodec;

impl ReplicationCodec for SilentCodec {
    type Data = ();
    type Input = ();

    fn apply(&mut self, _tick: u64, _delta: &TileDelta<()>) {}

    fn blob(
        &mut self,
        _tick: u64,
        _tier: Tier,
        _subjects: &[EntityId],
        _kind: BlobKind,
    ) -> TileBlob {
        TileBlob {
            bytes: Bytes::new(),
            ranges: Vec::new(),
        }
    }

    fn refresh(&mut self, _subject: EntityId) {}

    fn hold(&mut self, _viewer: ViewerId, _change: Hold<'_>, _chunks: &mut Vec<Bytes>) {}

    fn finish_tick(&mut self, _tick: u64, _out: &mut Vec<ViewerBytes>) {}

    fn receive(&mut self, (): ()) {}

    fn tracking_range(&self, _subject: EntityId) -> Option<u32> {
        Some(48)
    }

    fn position(&self, _subject: EntityId) -> Option<[f64; 3]> {
        Some([0.0; 3])
    }
}

fn deltas(tick: u64, tiles: &[TileKey], event: fn() -> EntityEvent<()>) -> TileDeltas<()> {
    TileDeltas {
        tick,
        tiles: tiles
            .iter()
            .enumerate()
            .map(|(index, &tile)| TileDelta {
                tile,
                events: (0..4)
                    .map(|subject| SubjectEvent {
                        subject: EntityId(index as u64 * 16 + subject),
                        event: event(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

#[test]
fn a_warm_tick_of_moves_allocates_nothing_in_the_muxer() {
    let tiles = [TileKey::new(0, 0, 0), TileKey::new(1, 0, 0)];
    let mut muxer = Muxer::new(SilentCodec, NonZeroU32::new(32).expect("a tile width"));
    muxer.subscribe(
        ViewerId(1),
        View {
            center: tiles[0],
            radius: TileRadius::new(2, 0, 2),
            subject: None,
        },
    );
    muxer.publish(&deltas(0, &tiles, || EntityEvent::Spawn(())));
    let moves: Vec<TileDeltas<()>> = (1..8)
        .map(|tick| deltas(tick, &tiles, || EntityEvent::Move(())))
        .collect();
    let (warm, measured) = moves.split_at(3);
    for tick in warm {
        muxer.publish(tick);
        muxer.take_output().for_each(drop);
    }

    let before = allocations();
    for tick in measured {
        muxer.publish(tick);
        muxer.take_output().for_each(drop);
    }

    assert_eq!(
        allocations() - before,
        0,
        "a moves-only tick reuses its buffers"
    );
}

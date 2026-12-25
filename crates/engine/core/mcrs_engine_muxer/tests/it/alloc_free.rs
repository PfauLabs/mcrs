use std::num::NonZeroU32;

use bytes::Bytes;
use mcrs_engine_crowd::{Band, Limits};
use mcrs_engine_muxer::{Muxer, TileRadius, View};
use mcrs_engine_tile_delta::{
    CrowdTable, EntityEvent, Hold, Part, ReplicationCodec, SubjectEvent, TileDelta, TileDeltas,
    ViewerBytes, ViewerId,
};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_test_alloc::{CountingAllocator, allocations};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct SilentCodec {
    range: Option<u32>,
    position: [f64; 3],
    movers: u64,
}

impl ReplicationCodec for SilentCodec {
    type Data = ();
    type Input = [f64; 3];

    fn apply(&mut self, _tick: u64, _delta: &TileDelta<()>) {}

    fn start_body(&mut self, _subject: EntityId) {}

    fn write_news(&mut self, tick: u64, table: &mut CrowdTable) {
        for subject in (0..self.movers).map(EntityId) {
            for band in Band::ALL {
                if band.is_due(subject, tick) {
                    table.write(subject, Part::Update(band), |bytes| {
                        bytes.extend_from_slice(b"move");
                    });
                }
            }
        }
    }

    fn write_removal(&mut self, _subject: EntityId, _table: &mut CrowdTable) {}

    fn write_spawn(&mut self, _subject: EntityId, _table: &mut CrowdTable) {}

    fn hold(&mut self, _viewer: ViewerId, _change: Hold<'_>, _chunks: &mut Vec<Bytes>) {}

    fn finish_tick(&mut self, _tick: u64, _out: &mut Vec<ViewerBytes>) {}

    fn receive(&mut self, position: [f64; 3]) {
        self.position = position;
    }

    fn tracking_range(&self, _subject: EntityId) -> Option<u32> {
        self.range
    }

    fn position(&self, _subject: EntityId) -> Option<[f64; 3]> {
        Some(self.position)
    }

    fn is_behind(&self, _viewer: ViewerId) -> bool {
        false
    }
}

fn muxer(range: Option<u32>) -> Muxer<SilentCodec> {
    let codec = SilentCodec {
        range,
        position: [0.0; 3],
        movers: 0,
    };
    Muxer::new(codec, NonZeroU32::new(32).expect("a tile width"), None)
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
    let mut muxer = muxer(Some(48));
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
        drop(muxer.take_output());
    }

    let before = allocations();
    for tick in measured {
        muxer.publish(tick);
        drop(muxer.take_output());
    }

    assert_eq!(
        allocations() - before,
        0,
        "a moves-only tick reuses its buffers"
    );
}

fn allocations_of_hidden_crossings(viewers: u64) -> usize {
    let tiles = [TileKey::new(0, 0, 0), TileKey::new(1, 0, 0)];
    let mut muxer = muxer(None);
    let event = |subject: u64, event| SubjectEvent {
        subject: EntityId(subject),
        event,
    };
    let spawns = (0..60).flat_map(|subject| {
        let hides = subject >= 40;
        std::iter::once(event(subject, EntityEvent::Spawn(())))
            .chain(hides.then(|| event(subject, EntityEvent::Hide)))
    });
    muxer.publish(&TileDeltas {
        tick: 0,
        tiles: vec![TileDelta {
            tile: tiles[0],
            events: spawns.collect(),
        }],
    });
    for viewer in 0..viewers {
        let view = View {
            center: tiles[0],
            radius: TileRadius::new(4, 0, 4),
            subject: Some(EntityId(viewer)),
        };
        muxer.subscribe(ViewerId(viewer), view);
    }
    let crossings: Vec<TileDeltas<()>> = (1..9)
        .map(|tick| {
            let from = tiles[(tick as usize + 1) % 2];
            let to = tiles[tick as usize % 2];
            let crossing = |tile, next: fn(TileKey, TileKey) -> EntityEvent<()>| TileDelta {
                tile,
                events: (40..60)
                    .map(|subject| event(subject, next(from, to)))
                    .collect(),
            };
            TileDeltas {
                tick,
                tiles: vec![
                    crossing(from, |_, to| EntityEvent::Leave { to }),
                    crossing(to, |from, _| EntityEvent::Enter { from }),
                ],
            }
        })
        .collect();
    let (warm, measured) = crossings.split_at(4);
    for tick in warm {
        muxer.publish(tick);
        drop(muxer.take_output());
    }
    let before = allocations();
    for tick in measured {
        muxer.publish(tick);
        drop(muxer.take_output());
    }
    allocations() - before
}

#[test]
fn a_hidden_subject_that_crosses_tiles_costs_the_same_for_any_number_of_viewers() {
    assert_eq!(
        allocations_of_hidden_crossings(40),
        allocations_of_hidden_crossings(1)
    );
}

#[test]
fn a_viewer_that_moves_plans_only_the_tiles_with_subjects() {
    let mut muxer = muxer(None);
    muxer.subscribe(
        ViewerId(1),
        View {
            center: TileKey::new(0, 0, 0),
            radius: TileRadius::new(4, 0, 4),
            subject: Some(EntityId(1)),
        },
    );
    let mut walk = |ticks: std::ops::Range<u64>| {
        for tick in ticks {
            muxer.receive([tick as f64, 0.0, 0.0]);
            muxer.publish(&deltas(tick, &[], || EntityEvent::Move(())));
            drop(muxer.take_output());
        }
    };
    walk(1..4);

    let before = allocations();
    walk(4..8);

    assert_eq!(
        allocations() - before,
        0,
        "no tile of the view has a subject"
    );
}

fn allocations_of_a_crowd(viewers: u64, limits: Option<Limits>) -> usize {
    const PLAYERS: u64 = 64;
    let tile = TileKey::new(0, 0, 0);
    let tick_of = |tick, event: fn() -> EntityEvent<()>| {
        let events = (0..PLAYERS)
            .map(|subject| SubjectEvent {
                subject: EntityId(subject),
                event: event(),
            })
            .collect();
        TileDeltas {
            tick,
            tiles: vec![TileDelta { tile, events }],
        }
    };
    let codec = SilentCodec {
        range: None,
        position: [0.0; 3],
        movers: PLAYERS,
    };
    let mut muxer = Muxer::new(codec, NonZeroU32::new(32).expect("a tile width"), limits);
    muxer.publish(&tick_of(0, || EntityEvent::Spawn(())));
    for viewer in 0..viewers {
        let view = View {
            center: tile,
            radius: TileRadius::new(4, 0, 4),
            subject: Some(EntityId(viewer)),
        };
        muxer.subscribe(ViewerId(viewer), view);
    }
    let moves: Vec<TileDeltas<()>> = (1..81)
        .map(|tick| tick_of(tick, || EntityEvent::Move(())))
        .collect();
    let (warm, measured) = moves.split_at(40);
    for tick in warm {
        muxer.publish(tick);
        drop(muxer.take_output());
    }

    let mut outputs = 0;
    let before = allocations();
    for tick in measured {
        muxer.publish(tick);
        outputs += muxer.take_output().viewers.len();
    }

    assert_eq!(outputs, measured.len() * viewers as usize);
    let buffers = allocations() - before;
    assert!(buffers <= 5 * measured.len(), "{buffers}");
    buffers
}

#[test]
fn a_warm_tick_of_a_crowd_gives_away_as_many_buffers_for_any_number_of_viewers() {
    let limits = Limits {
        shown: 48,
        full_rate: 8,
    };
    for limits in [None, Some(limits)] {
        let buffers = [1, 16, 48].map(|viewers| allocations_of_a_crowd(viewers, limits));
        assert_eq!(buffers, [buffers[0]; 3], "{limits:?}");
    }
}

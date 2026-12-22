use std::collections::BTreeMap;

use bytes::Bytes;
use glam::DVec3;
use mcrs_engine_tile_delta::{
    EntityEvent, Hold, ReplicationCodec, SubjectEvent, Tier, TileDelta, ViewerBytes, ViewerId,
};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::{Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerInfoUpdate;
use mcrs_minecraft_replication::{PlayerData, PlayerEntries, PlayerSpawn, Pose, ReplicationData};
use mcrs_minecraft_replication_codec::{EntityCodec, LIST_INTERVAL_TICKS, LISTED_CAP};
use mcrs_minecraft_wire::Decode;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
struct InfoEvent {
    uuid: Uuid,
    added: bool,
    listed: Option<bool>,
}

fn spawn_event(raw: u64, username: &str, x: f64) -> SubjectEvent<ReplicationData> {
    SubjectEvent {
        subject: EntityId(raw),
        event: EntityEvent::Spawn(
            PlayerData::Spawn(PlayerSpawn {
                viewer: ViewerId(raw),
                uuid: Uuid::from_u128(u128::from(raw)),
                username: username.to_owned(),
                properties: Vec::new(),
                pose: Pose {
                    position: DVec3::new(x, 64.0, 0.5),
                    look: Look::default(),
                },
                game_mode: GameMode::Survival,
                attributes: Vec::new(),
                entries: PlayerEntries::default(),
            })
            .into(),
        ),
    }
}

fn data_event(raw: u64, data: PlayerData) -> SubjectEvent<ReplicationData> {
    SubjectEvent {
        subject: EntityId(raw),
        event: EntityEvent::Data(data.into()),
    }
}

fn apply_events(codec: &mut EntityCodec, tick: u64, events: Vec<SubjectEvent<ReplicationData>>) {
    codec.apply(
        tick,
        &TileDelta {
            tile: TileKey::new(0, 0, 0),
            events,
        },
    );
}

fn finish_range(
    codec: &mut EntityCodec,
    start_tick: u64,
    count: u64,
) -> BTreeMap<ViewerId, Vec<Bytes>> {
    let mut all: BTreeMap<ViewerId, Vec<Bytes>> = BTreeMap::new();
    for tick in start_tick..start_tick + count {
        let mut finished = Vec::new();
        codec.finish_tick(tick, &mut finished);
        for ViewerBytes { viewer, chunks } in finished {
            all.entry(viewer).or_default().extend(chunks);
        }
    }
    all
}

fn info_events(chunks: &[Bytes]) -> Vec<InfoEvent> {
    let mut out = Vec::new();
    for chunk in chunks {
        let Some(mut slice) = chunk.get(4..) else {
            continue;
        };
        let Ok(id) = VarInt::decode(&mut slice) else {
            continue;
        };
        if id.0 != ClientboundPlayerInfoUpdate::ID {
            continue;
        }
        let Ok(update) = ClientboundPlayerInfoUpdate::decode(&mut slice) else {
            continue;
        };
        for entry in update.entries.iter() {
            out.push(InfoEvent {
                uuid: entry.player_uuid,
                added: update.actions.add_player(),
                listed: update.actions.update_listed().then_some(entry.listed),
            });
        }
    }
    out
}

fn viewer_info(sent: &BTreeMap<ViewerId, Vec<Bytes>>, raw: u64) -> Vec<InfoEvent> {
    info_events(sent.get(&ViewerId(raw)).map_or(&[], Vec::as_slice))
}

#[test]
fn unlist_and_relist_update_other_viewers_and_keep_own_entry_listed() {
    let mut codec = EntityCodec::default();
    let u1 = Uuid::from_u128(1);
    let u2 = Uuid::from_u128(2);
    apply_events(
        &mut codec,
        0,
        vec![spawn_event(1, "Alice", 0.0), spawn_event(2, "Bob", 1.0)],
    );
    let joined = finish_range(&mut codec, 0, 1);
    assert_eq!(
        viewer_info(&joined, 1),
        vec![
            InfoEvent {
                uuid: u2,
                added: true,
                listed: None,
            },
            InfoEvent {
                uuid: u2,
                added: false,
                listed: Some(true),
            },
        ]
    );
    assert_eq!(
        viewer_info(&joined, 2),
        vec![
            InfoEvent {
                uuid: u1,
                added: true,
                listed: None,
            },
            InfoEvent {
                uuid: u1,
                added: false,
                listed: Some(true),
            },
        ]
    );

    apply_events(&mut codec, 1, vec![data_event(2, PlayerData::Unlist)]);
    let unlisted = finish_range(&mut codec, 1, LIST_INTERVAL_TICKS);
    assert_eq!(
        viewer_info(&unlisted, 1),
        vec![InfoEvent {
            uuid: u2,
            added: false,
            listed: Some(false),
        }]
    );
    assert_eq!(viewer_info(&unlisted, 2), Vec::new());

    let relist_tick = 1 + LIST_INTERVAL_TICKS;
    apply_events(
        &mut codec,
        relist_tick,
        vec![data_event(2, PlayerData::List)],
    );
    let relisted = finish_range(&mut codec, relist_tick, LIST_INTERVAL_TICKS);
    assert_eq!(
        viewer_info(&relisted, 1),
        vec![InfoEvent {
            uuid: u2,
            added: false,
            listed: Some(true),
        }]
    );
}

#[test]
fn visible_unlisted_player_sends_profile_unlisted_on_join_and_never_lists() {
    let mut codec = EntityCodec::default();
    let u1 = Uuid::from_u128(1);
    let u2 = Uuid::from_u128(2);
    apply_events(&mut codec, 0, vec![spawn_event(1, "Alice", 0.0)]);
    let _ = finish_range(&mut codec, 0, 1);

    apply_events(
        &mut codec,
        1,
        vec![
            spawn_event(2, "Bob", 1.0),
            data_event(2, PlayerData::Unlist),
        ],
    );
    let mut gained = Vec::new();
    codec.hold(
        ViewerId(1),
        Hold::Gain {
            subject: EntityId(2),
            tier: Tier::NEAREST,
        },
        &mut gained,
    );
    assert_eq!(
        info_events(&gained),
        vec![InfoEvent {
            uuid: u2,
            added: true,
            listed: None,
        }]
    );

    let after = finish_range(&mut codec, 1, LIST_INTERVAL_TICKS + 1);
    assert_eq!(viewer_info(&after, 1), Vec::new());
    assert_eq!(
        viewer_info(&after, 2),
        vec![
            InfoEvent {
                uuid: u1,
                added: true,
                listed: None,
            },
            InfoEvent {
                uuid: u1,
                added: false,
                listed: Some(true),
            },
        ]
    );
}

#[test]
fn hidden_unlisted_player_from_join_tick_sends_nothing_to_other_viewers() {
    let mut codec = EntityCodec::default();
    let u1 = Uuid::from_u128(1);
    apply_events(&mut codec, 0, vec![spawn_event(1, "Alice", 0.0)]);
    let _ = finish_range(&mut codec, 0, 1);

    apply_events(
        &mut codec,
        1,
        vec![
            spawn_event(2, "Ghost", 1.0),
            data_event(2, PlayerData::Hide),
            data_event(2, PlayerData::Unlist),
        ],
    );
    let mut gained = Vec::new();
    codec.hold(
        ViewerId(1),
        Hold::Gain {
            subject: EntityId(2),
            tier: Tier::NEAREST,
        },
        &mut gained,
    );
    assert!(gained.is_empty());

    let after = finish_range(&mut codec, 1, LIST_INTERVAL_TICKS + 1);
    assert!(!after.contains_key(&ViewerId(1)));

    let late_tick = 2 + LIST_INTERVAL_TICKS;
    apply_events(&mut codec, late_tick, vec![spawn_event(3, "Carol", 2.0)]);
    let mut late_gain = Vec::new();
    codec.hold(
        ViewerId(3),
        Hold::Gain {
            subject: EntityId(2),
            tier: Tier::NEAREST,
        },
        &mut late_gain,
    );
    assert!(late_gain.is_empty());
    let late_after = finish_range(&mut codec, late_tick, 1);
    assert_eq!(
        viewer_info(&late_after, 3),
        vec![
            InfoEvent {
                uuid: u1,
                added: true,
                listed: None,
            },
            InfoEvent {
                uuid: u1,
                added: false,
                listed: Some(true),
            },
        ]
    );
}

#[test]
fn hidden_listed_player_stays_in_the_player_list() {
    let mut codec = EntityCodec::default();
    let u2 = Uuid::from_u128(2);
    apply_events(
        &mut codec,
        0,
        vec![spawn_event(1, "Alice", 0.0), spawn_event(2, "Dead", 1.0)],
    );
    let _ = finish_range(&mut codec, 0, 1);

    apply_events(&mut codec, 1, vec![data_event(2, PlayerData::Hide)]);
    let after = finish_range(&mut codec, 1, LIST_INTERVAL_TICKS + 1);
    assert_eq!(viewer_info(&after, 1), Vec::new());

    let late_tick = 2 + LIST_INTERVAL_TICKS;
    apply_events(&mut codec, late_tick, vec![spawn_event(3, "Carol", 2.0)]);
    let late_after = finish_range(&mut codec, late_tick, 1);
    assert!(viewer_info(&late_after, 3).contains(&InfoEvent {
        uuid: u2,
        added: false,
        listed: Some(true),
    }));
}

#[test]
fn unlisted_players_do_not_consume_slots_in_the_listed_cap() {
    let mut codec = EntityCodec::default();
    let mut events = vec![spawn_event(1, "Viewer", 0.0)];
    for raw in [2u64, 3] {
        events.push(spawn_event(raw, "Ghost", (raw - 1) as f64));
        events.push(data_event(raw, PlayerData::Hide));
        events.push(data_event(raw, PlayerData::Unlist));
    }
    let mut expected_listed = Vec::new();
    for offset in 0..LISTED_CAP {
        let raw = (4 + offset) as u64;
        events.push(spawn_event(raw, "Listed", (10 + offset) as f64));
        if offset + 1 < LISTED_CAP {
            expected_listed.push(Uuid::from_u128(u128::from(raw)));
        }
    }

    apply_events(&mut codec, 0, events);
    let sent = finish_range(&mut codec, 0, 1);
    let received = viewer_info(&sent, 1);
    let listed_uuids: Vec<Uuid> = received
        .iter()
        .filter_map(|event| (event.listed == Some(true)).then_some(event.uuid))
        .collect();
    let added_uuids: Vec<Uuid> = received
        .iter()
        .filter_map(|event| event.added.then_some(event.uuid))
        .collect();
    assert_eq!(listed_uuids, expected_listed);
    assert!(!added_uuids.contains(&Uuid::from_u128(2)));
    assert!(!added_uuids.contains(&Uuid::from_u128(3)));
}

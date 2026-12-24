use std::collections::BTreeSet;

use bytes::Bytes;
use glam::DVec3;
use mcrs_engine_tile_delta::{
    EntityEvent, Hold, ReplicationCodec, SubjectEvent, Tier, TileDelta, ViewerId,
};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_protocol::{Packet, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_replication::{
    PlayerData, PlayerEntries, PlayerProfile, PlayerSpawn, Pose, ReplicationData,
};
use mcrs_minecraft_replication_codec::EntityCodec;
use mcrs_minecraft_wire::Decode;
use uuid::Uuid;

const VIEWER: ViewerId = ViewerId(1);
const SUBJECT: EntityId = EntityId(2);

#[derive(Debug, PartialEq, Eq)]
enum Sent {
    Profile { uuid: Uuid, username: String },
    Added(Uuid),
    Other,
}

fn profile(username: &str) -> PlayerProfile {
    PlayerProfile {
        username: username.to_owned(),
        properties: Vec::new(),
    }
}

fn uuid(raw: u64) -> Uuid {
    Uuid::from_u128(u128::from(raw))
}

pub(crate) fn spawn(
    raw: u64,
    spawn_profile: Option<PlayerProfile>,
) -> SubjectEvent<ReplicationData> {
    SubjectEvent {
        subject: EntityId(raw),
        event: EntityEvent::Spawn(
            PlayerData::Spawn(PlayerSpawn {
                viewer: ViewerId(raw),
                uuid: uuid(raw),
                pose: Pose {
                    position: DVec3::new(raw as f64, 64.0, 0.5),
                    look: Look::default(),
                },
                spawn_profile,
                attributes: Vec::new(),
                entries: PlayerEntries::default(),
            })
            .into(),
        ),
    }
}

fn change(spawn_profile: Option<PlayerProfile>) -> SubjectEvent<ReplicationData> {
    SubjectEvent {
        subject: SUBJECT,
        event: EntityEvent::Data(PlayerData::SpawnProfile(spawn_profile).into()),
    }
}

struct Edge {
    codec: EntityCodec,
    tick: u64,
}

impl Edge {
    fn start(events: Vec<SubjectEvent<ReplicationData>>) -> Self {
        let mut edge = Self {
            codec: EntityCodec::default(),
            tick: 0,
        };
        edge.apply(events);
        edge
    }

    fn apply(&mut self, events: Vec<SubjectEvent<ReplicationData>>) -> BTreeSet<ViewerId> {
        self.codec.apply(
            self.tick,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events,
            },
        );
        let mut finished = Vec::new();
        self.codec.finish_tick(self.tick, &mut finished);
        self.tick += 1;
        finished
            .into_iter()
            .filter(|sent| !sent.chunks.is_empty())
            .map(|sent| sent.viewer)
            .collect()
    }

    fn see_chunks(&mut self) -> Vec<Bytes> {
        let mut chunks = Vec::new();
        let gain = Hold::Gain {
            subject: SUBJECT,
            tier: Tier::NEAREST,
        };
        self.codec.hold(VIEWER, gain, &mut chunks);
        chunks
    }

    fn see(&mut self) -> Vec<Sent> {
        sent(&self.see_chunks())
    }

    fn lose(&mut self) -> Vec<Sent> {
        let mut chunks = Vec::new();
        self.codec.hold(
            VIEWER,
            Hold::Lose {
                subjects: &[SUBJECT],
            },
            &mut chunks,
        );
        sent(&chunks)
    }
}

fn sent(chunks: &[Bytes]) -> Vec<Sent> {
    chunks
        .iter()
        .flat_map(|chunk| record_packets(chunk))
        .map(|packet| {
            let mut packet = packet.unwrap();
            let id = VarInt::decode(&mut packet).unwrap().0;
            assert_ne!(id, ClientboundPlayerInfoRemove::ID);
            if id == ClientboundAddEntity::ID {
                return Sent::Added(ClientboundAddEntity::decode(&mut packet).unwrap().uuid);
            }
            if id != ClientboundPlayerInfoUpdate::ID {
                return Sent::Other;
            }
            let update = ClientboundPlayerInfoUpdate::decode(&mut packet).unwrap();
            assert_eq!(update.actions.into_bits(), 0x01, "only \"add player\"");
            assert_eq!(update.entries.len(), 1);
            Sent::Profile {
                uuid: update.entries[0].player_uuid,
                username: update.entries[0].username.to_string(),
            }
        })
        .collect()
}

fn with_profile() -> Vec<Sent> {
    vec![
        Sent::Other,
        Sent::Profile {
            uuid: uuid(2),
            username: "Bob".to_owned(),
        },
        Sent::Added(uuid(2)),
        Sent::Other,
    ]
}

fn without_profile() -> Vec<Sent> {
    vec![Sent::Other, Sent::Added(uuid(2)), Sent::Other]
}

#[test]
fn each_spawn_of_an_unlisted_player_has_its_profile_directly_before_it() {
    let mut edge = Edge::start(vec![spawn(1, None), spawn(2, Some(profile("Bob")))]);
    for _ in 0..2 {
        assert_eq!(edge.see(), with_profile(), "PLIST-UNL-003");
        assert_eq!(edge.lose(), [Sent::Other], "PLIST-UNL-006");
    }
}

#[test]
fn a_change_of_the_mark_sends_nothing_and_changes_the_next_spawn() {
    let mut edge = Edge::start(vec![spawn(1, None), spawn(2, None)]);
    assert_eq!(edge.see(), without_profile());

    assert_eq!(
        edge.apply(vec![change(Some(profile("Bob")))]),
        BTreeSet::new()
    );
    edge.lose();
    assert_eq!(edge.see(), with_profile());

    assert_eq!(edge.apply(vec![change(None)]), BTreeSet::new());
    edge.lose();
    assert_eq!(edge.see(), without_profile());
}

#[test]
fn the_spawn_of_a_player_is_one_chunk_with_its_profile_and_entity() {
    for profile in [None, Some(profile("Bob"))] {
        let mut edge = Edge::start(vec![spawn(1, None), spawn(2, profile.clone())]);
        let chunks = edge.see_chunks();
        assert_eq!(chunks.len(), 1, "PLIST-UNL-003");
        let expected = if profile.is_some() {
            with_profile()
        } else {
            without_profile()
        };
        assert_eq!(sent(&chunks), expected);
    }
}

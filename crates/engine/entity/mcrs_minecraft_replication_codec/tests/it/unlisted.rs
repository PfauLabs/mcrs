use std::collections::BTreeSet;

use glam::DVec3;
use mcrs_engine_tile_delta::{
    CrowdTable, EntityEvent, Part, ReplicationCodec, SubjectEvent, TileDelta, ViewerId,
};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::{Packet, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_replication::{
    EntryBytes, PlayerData, PlayerEntries, PlayerProfile, PlayerSpawn, Pose, ReplicationData,
};
use mcrs_minecraft_replication_codec::EntityCodec;
use mcrs_minecraft_wire::Decode;
use uuid::Uuid;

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
        properties: ProfileProperties::default(),
    }
}

fn uuid(raw: u32) -> Uuid {
    Uuid::from_u128(u128::from(raw))
}

fn spawn(raw: u32, spawn_profile: Option<PlayerProfile>) -> SubjectEvent<ReplicationData> {
    SubjectEvent {
        subject: EntityId(raw),
        event: EntityEvent::Spawn(
            PlayerData::Spawn(PlayerSpawn {
                viewer: ViewerId(raw),
                uuid: uuid(raw),
                pose: Pose {
                    position: DVec3::new(f64::from(raw), 64.0, 0.5),
                    look: Look::default(),
                },
                spawn_profile,
                attributes: Vec::new(),
                entries: PlayerEntries::default(),
                held: EntryBytes::default(),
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

    fn see(&mut self) -> Vec<Sent> {
        let mut table = CrowdTable::default();
        self.codec.write_spawn(SUBJECT, &mut table);
        sent(table.spawn(SUBJECT).unwrap())
    }

    fn lose(&mut self) -> Vec<Sent> {
        let mut table = CrowdTable::default();
        self.codec.write_removal(SUBJECT, &mut table);
        sent(table.part(SUBJECT, Part::Removal))
    }
}

fn sent(records: &[u8]) -> Vec<Sent> {
    record_packets(records)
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

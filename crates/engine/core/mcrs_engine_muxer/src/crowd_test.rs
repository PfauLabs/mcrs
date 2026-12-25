use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use glam::DVec3;
use mcrs_engine_crowd::{Band, Limits};
use mcrs_engine_tile_delta::{
    EntityEvent, SubjectEvent, TileDelta, TileDeltas, ViewerId, ViewerPart, WorldOutput,
};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_key::{EntityId, TILE_WIDTH, TileKey};
use mcrs_minecraft_protocol::table::Decoded;
use mcrs_minecraft_protocol::{Decode, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::clientbound::{PositionPath, VecDelta};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::{self, ClientboundGamePacket};
use mcrs_minecraft_protocol_field::{ByteAngle, position_delta};
use mcrs_minecraft_random::{Random, legacy::LegacyRandom};
use mcrs_minecraft_replication::{
    PlayerData, PlayerEntries, PlayerSpawn, Pose, ReplicationData, wire_id,
};
use mcrs_minecraft_replication_codec::EntityCodec;
use uuid::Uuid;

use crate::muxer::Muxer;
use crate::view::{TileRadius, View};

const LIMITS: Limits = Limits {
    shown: 40,
    full_rate: 12,
};

const RADIUS: TileRadius = TileRadius::new(2, 0, 2);

const SLOWEST_INTERVAL: u64 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    position: [i64; 3],
    yaw: ByteAngle,
    pitch: ByteAngle,
}

impl Seen {
    fn new(position: DVec3, yaw: ByteAngle, pitch: ByteAngle) -> Self {
        let steps = position * position_delta::STEPS_PER_BLOCK + 0.5;
        Self {
            position: steps.floor().as_i64vec3().to_array(),
            yaw,
            pitch,
        }
    }

    fn of(pose: &Pose) -> Self {
        Self::new(
            pose.position,
            ByteAngle::from_degrees(pose.look.yaw),
            ByteAngle::from_degrees(pose.look.pitch),
        )
    }
}

#[derive(Default)]
struct Client {
    entities: BTreeMap<i32, (DVec3, ByteAngle, ByteAngle)>,
}

impl Client {
    fn receive(&mut self, records: &[u8]) {
        for packet in record_packets(records) {
            let mut packet = packet.unwrap();
            let id = VarInt::decode(&mut packet).unwrap().0;
            let Decoded::Packet(packet) = game_clientbound::decode(id, &mut packet).unwrap() else {
                panic!("the client does not know packet {id}");
            };
            self.apply(packet);
        }
    }

    fn apply(&mut self, packet: ClientboundGamePacket<'_>) {
        use ClientboundGamePacket as Packet;
        match packet {
            Packet::ClientboundAddEntity(add) => {
                let entity = (add.pos, add.yaw, add.pitch);
                let known = self.entities.insert(add.id.0, entity);
                assert_eq!(known, None, "{} spawns twice", add.id.0);
            }
            Packet::ClientboundRemoveEntities(remove) => {
                for id in remove.entity_ids {
                    assert!(self.entities.remove(&id.0).is_some(), "{} is gone", id.0);
                }
            }
            Packet::ClientboundEntityPositionSync(sync) => {
                let PositionPath::Linear(position) = sync.position else {
                    panic!("a player moves in one step");
                };
                let yaw = ByteAngle::from_degrees(sync.look.yaw);
                let pitch = ByteAngle::from_degrees(sync.look.pitch);
                *self.entity(sync.entity_id) = (position, yaw, pitch);
            }
            Packet::ClientboundMoveEntityPos(step) => self.step(step.entity_id, &step.delta),
            Packet::ClientboundMoveEntityPosRot(step) => {
                self.step(step.entity_id, &step.delta);
                self.turn(step.entity_id, step.y_rot, step.x_rot);
            }
            Packet::ClientboundMoveEntityRot(turn) => {
                self.turn(turn.entity_id, turn.y_rot, turn.x_rot);
            }
            _ => {}
        }
    }

    fn entity(&mut self, id: VarInt) -> &mut (DVec3, ByteAngle, ByteAngle) {
        self.entities
            .get_mut(&id.0)
            .unwrap_or_else(|| panic!("an update of {}, which the client does not have", id.0))
    }

    fn step(&mut self, id: VarInt, delta: &VecDelta) {
        let &VecDelta::Linear(delta) = delta else {
            panic!("a player moves in one step");
        };
        let (position, ..) = self.entity(id);
        *position = position_delta::decode(*position, delta);
    }

    fn turn(&mut self, id: VarInt, to_yaw: ByteAngle, to_pitch: ByteAngle) {
        let (_, yaw, pitch) = self.entity(id);
        (*yaw, *pitch) = (to_yaw, to_pitch);
    }
}

struct Player {
    pose: Pose,
    is_hidden: bool,
}

struct World {
    limits: Option<Limits>,
    muxer: Muxer<EntityCodec>,
    players: BTreeMap<EntityId, Player>,
    clients: BTreeMap<EntityId, Client>,
    tiles: BTreeMap<TileKey, Vec<SubjectEvent<ReplicationData>>>,
    subscribers: BTreeSet<EntityId>,
    left: Vec<EntityId>,
    random: LegacyRandom,
    tick: u64,
}

impl World {
    fn new(limits: Option<Limits>, tick: u64) -> Self {
        Self {
            limits,
            muxer: Muxer::new(EntityCodec::default(), TILE_WIDTH, limits),
            players: BTreeMap::new(),
            clients: BTreeMap::new(),
            tiles: BTreeMap::new(),
            subscribers: BTreeSet::new(),
            left: Vec::new(),
            random: LegacyRandom::new(42),
            tick,
        }
    }

    fn event(&mut self, tile: TileKey, subject: EntityId, event: EntityEvent<ReplicationData>) {
        let events = self.tiles.entry(tile).or_default();
        events.push(SubjectEvent { subject, event });
    }

    fn within(&mut self, spread: f64) -> f64 {
        (self.random.next_f64() * 2.0 - 1.0) * spread
    }

    fn anywhere(&mut self) -> DVec3 {
        DVec3::new(self.within(70.0), 64.0, self.within(70.0))
    }

    fn one_in(&mut self, chance: u32) -> bool {
        self.random.next_u32_bound(chance) == 0
    }

    fn join(&mut self, subject: EntityId) {
        let pose = Pose {
            position: self.anywhere(),
            look: Look::default(),
        };
        let spawn = PlayerSpawn {
            viewer: ViewerId(subject.0),
            uuid: Uuid::from_u128(u128::from(subject.0)),
            pose,
            spawn_profile: None,
            attributes: Vec::new(),
            entries: PlayerEntries::default(),
        };
        let spawn = EntityEvent::Spawn(PlayerData::Spawn(spawn).into());
        self.event(TileKey::at(pose.position), subject, spawn);
        let is_hidden = false;
        self.players.insert(subject, Player { pose, is_hidden });
        self.clients.insert(subject, Client::default());
        self.subscribers.insert(subject);
    }

    fn leave(&mut self, subject: EntityId) {
        let player = self.players.remove(&subject).unwrap();
        let tile = TileKey::at(player.pose.position);
        self.event(tile, subject, EntityEvent::Despawn);
        self.clients.remove(&subject);
        self.left.push(subject);
    }

    fn place(&mut self, subject: EntityId, pose: Pose) {
        let player = self.players.get_mut(&subject).unwrap();
        let from = TileKey::at(player.pose.position);
        let to = TileKey::at(pose.position);
        player.pose = pose;
        if from != to {
            self.event(from, subject, EntityEvent::Leave { to });
            self.event(to, subject, EntityEvent::Enter { from });
            self.subscribers.insert(subject);
        }
        self.event(
            to,
            subject,
            EntityEvent::Move(PlayerData::Pose(pose).into()),
        );
    }

    fn act(&mut self, subject: EntityId) {
        let Player { pose, is_hidden } = self.players[&subject];
        if self.one_in(150) {
            let to = if is_hidden {
                EntityEvent::Show
            } else {
                EntityEvent::Hide
            };
            self.players.get_mut(&subject).unwrap().is_hidden = !is_hidden;
            self.event(TileKey::at(pose.position), subject, to);
        }
        let respawns = self.one_in(200);
        if respawns || self.one_in(200) {
            let position = self.anywhere();
            self.place(subject, Pose { position, ..pose });
            if respawns {
                self.event(TileKey::at(position), subject, EntityEvent::Respawn);
            }
        } else if self.one_in(2) {
            let step = DVec3::new(self.within(0.7), self.within(0.3), self.within(0.7));
            let look = if self.one_in(3) {
                Look {
                    yaw: self.within(180.0) as f32,
                    pitch: self.within(90.0) as f32,
                }
            } else {
                pose.look
            };
            let position = pose.position + step;
            self.place(subject, Pose { position, look });
        }
    }

    fn step(&mut self) {
        let tiles = std::mem::take(&mut self.tiles)
            .into_iter()
            .map(|(tile, events)| TileDelta { tile, events })
            .collect();
        let tick = self.tick;
        self.muxer.publish(&TileDeltas { tick, tiles });
        for subject in std::mem::take(&mut self.left) {
            self.muxer.unsubscribe(ViewerId(subject.0));
        }
        for subject in std::mem::take(&mut self.subscribers) {
            let Some(player) = self.players.get(&subject) else {
                continue;
            };
            let view = View {
                center: TileKey::at(player.pose.position),
                radius: RADIUS,
                subject: Some(subject),
            };
            self.muxer.subscribe(ViewerId(subject.0), view);
        }
        let WorldOutput { batch, viewers } = self.muxer.take_output();
        for sent in viewers {
            let Some(client) = self.clients.get_mut(&EntityId(sent.viewer.0)) else {
                continue;
            };
            match sent.part {
                ViewerPart::Chunks(chunks) => {
                    chunks.iter().for_each(|chunk| client.receive(chunk));
                }
                ViewerPart::Picks(picks) => {
                    for &row in batch.picks(&picks) {
                        client.receive(batch.table.row(row));
                    }
                }
            }
        }
        self.tick += 1;
    }

    fn assert_clients(&self, tick: u64, is_quiet: bool) {
        for (viewer, client) in &self.clients {
            let shown = self.muxer.shown(ViewerId(viewer.0)).as_slice();
            match self.limits {
                Some(limits) => assert!(shown.len() <= limits.shown),
                None => assert!(shown.iter().all(|shown| shown.sent == Band::Near)),
            }
            let held: BTreeSet<i32> = shown.iter().map(|shown| wire_id(shown.subject).0).collect();
            let known: BTreeSet<i32> = client.entities.keys().copied().collect();
            assert_eq!(known, held, "tick {tick}: the entities of {viewer:?}");
            let settled = shown
                .iter()
                .filter(|shown| is_quiet || shown.sent.is_due(shown.subject, tick));
            for shown in settled {
                let (position, yaw, pitch) = client.entities[&wire_id(shown.subject).0];
                assert_eq!(
                    Seen::new(position, yaw, pitch),
                    Seen::of(&self.players[&shown.subject].pose),
                    "tick {tick}: {viewer:?} sees {shown:?}"
                );
            }
        }
    }
}

#[test]
fn each_client_of_a_wild_crowd_shows_the_players_that_the_muxer_chose_where_they_stand() {
    for (limits, ticks) in [(None, 240..480), (Some(LIMITS), 0..480)] {
        run_a_wild_crowd(limits, ticks);
    }
}

fn run_a_wild_crowd(limits: Option<Limits>, ticks: Range<u64>) {
    let mut world = World::new(limits, ticks.start);
    let mut next = 1;
    for tick in ticks {
        let is_quiet = tick % 120 >= 100;
        let players: Vec<EntityId> = world.players.keys().copied().collect();
        if tick == 0 || tick == 240 {
            (next..next + 70).for_each(|subject| world.join(EntityId(subject)));
            next += 70;
        }
        if tick == 360 {
            (20..next - 20).for_each(|subject| world.leave(EntityId(subject)));
        } else if !is_quiet {
            players.into_iter().for_each(|subject| world.act(subject));
        }
        world.step();
        world.assert_clients(tick, tick % 120 >= 100 + SLOWEST_INTERVAL);
    }
}

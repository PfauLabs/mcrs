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
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::{ByteAngle, Hand, SwingAnimationKind, position_delta};
use mcrs_minecraft_random::{Random, legacy::LegacyRandom};
use mcrs_minecraft_replication::{
    PlayerData, PlayerEntries, PlayerSpawn, Pose, Recipients, ReplicationData, wire_id,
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

struct Entity {
    position: DVec3,
    yaw: ByteAngle,
    pitch: ByteAngle,
    shared_flags: u8,
    swung: Option<i32>,
    is_new: bool,
}

#[derive(Default)]
struct Client {
    entities: BTreeMap<i32, Entity>,
}

impl Client {
    fn start_output(&mut self) {
        for entity in self.entities.values_mut() {
            entity.swung = None;
            entity.is_new = false;
        }
    }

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
                let entity = Entity {
                    position: add.pos,
                    yaw: add.yaw,
                    pitch: add.pitch,
                    shared_flags: 0,
                    swung: None,
                    is_new: true,
                };
                let known = self.entities.insert(add.id.0, entity);
                assert!(known.is_none(), "{} spawns twice", add.id.0);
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
                let entity = self.entity(sync.entity_id);
                entity.position = position;
                entity.yaw = ByteAngle::from_degrees(sync.look.yaw);
                entity.pitch = ByteAngle::from_degrees(sync.look.pitch);
            }
            Packet::ClientboundSetEntityData(data) => {
                let entity = self.entity(data.entity_id);
                for entry in data.metadata.0 {
                    if let (0, MetaDataValue::Byte(flags)) = (entry.index, entry.value) {
                        entity.shared_flags = flags as u8;
                    }
                }
            }
            Packet::ClientboundSwingAnimation(swing) => {
                self.entity(swing.entity_id).swung = Some(swing.duration.0);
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

    fn entity(&mut self, id: VarInt) -> &mut Entity {
        self.entities
            .get_mut(&id.0)
            .unwrap_or_else(|| panic!("an update of {}, which the client does not have", id.0))
    }

    fn step(&mut self, id: VarInt, delta: &VecDelta) {
        let &VecDelta::Linear(delta) = delta else {
            panic!("a player moves in one step");
        };
        let entity = self.entity(id);
        entity.position = position_delta::decode(entity.position, delta);
    }

    fn turn(&mut self, id: VarInt, yaw: ByteAngle, pitch: ByteAngle) {
        let entity = self.entity(id);
        (entity.yaw, entity.pitch) = (yaw, pitch);
    }
}

struct Player {
    pose: Pose,
    is_hidden: bool,
    shared_flags: u8,
    swung: Option<i32>,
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
        let player = Player {
            pose,
            is_hidden: false,
            shared_flags: 0,
            swung: None,
        };
        self.players.insert(subject, player);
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
        let &Player {
            pose, is_hidden, ..
        } = &self.players[&subject];
        if self.one_in(150) {
            let to = if is_hidden {
                EntityEvent::Show
            } else {
                EntityEvent::Hide
            };
            let player = self.players.get_mut(&subject).unwrap();
            player.is_hidden = !is_hidden;
            player.swung = None;
            self.event(TileKey::at(pose.position), subject, to);
        }
        let respawns = self.one_in(200);
        if respawns || self.one_in(200) {
            let position = self.anywhere();
            self.place(subject, Pose { position, ..pose });
            if respawns {
                self.players.get_mut(&subject).unwrap().swung = None;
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
        } else if self.one_in(3) {
            self.swing_and_sneak(subject);
        }
    }

    fn swing_and_sneak(&mut self, subject: EntityId) {
        let tick = i32::try_from(self.tick).unwrap();
        let shared_flags = if self.one_in(2) { 2 } else { 0 };
        let player = self.players.get_mut(&subject).unwrap();
        player.swung = Some(tick);
        player.shared_flags = shared_flags;
        let tile = TileKey::at(player.pose.position);
        let swing = PlayerData::Swing {
            hand: Hand::Main,
            animation: SwingAnimationKind::Whack,
            duration: tick,
            recipients: Recipients::Observers,
        };
        let entries = PlayerData::Entries(PlayerEntries {
            shared_flags,
            ..PlayerEntries::default()
        });
        self.event(tile, subject, EntityEvent::Data(swing.into()));
        self.event(tile, subject, EntityEvent::Data(entries.into()));
    }

    fn start_output(&mut self) {
        for player in self.players.values_mut() {
            player.swung = None;
        }
        for client in self.clients.values_mut() {
            client.start_output();
        }
    }

    fn step(&mut self, merged: u64) {
        let tiles = std::mem::take(&mut self.tiles)
            .into_iter()
            .map(|(tile, events)| TileDelta { tile, events })
            .collect();
        let tick = self.tick;
        self.tick += 1;
        let deltas = TileDeltas { tick, tiles };
        if merged == 1 {
            self.muxer.publish(&deltas);
        } else {
            self.muxer.absorb(&deltas);
        }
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
    }

    fn deliver(&mut self) {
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
            for shown in shown {
                let entity = &client.entities[&wire_id(shown.subject).0];
                let player = &self.players[&shown.subject];
                assert_eq!(entity.shared_flags, player.shared_flags, "tick {tick}");
                if !entity.is_new {
                    assert_eq!(entity.swung, player.swung, "tick {tick}: {shown:?}");
                }
            }
            let settled = shown
                .iter()
                .filter(|shown| is_quiet || shown.sent.is_due(shown.subject, tick));
            for shown in settled {
                let entity = &client.entities[&wire_id(shown.subject).0];
                assert_eq!(
                    Seen::new(entity.position, entity.yaw, entity.pitch),
                    Seen::of(&self.players[&shown.subject].pose),
                    "tick {tick}: {viewer:?} sees {shown:?}"
                );
            }
        }
    }
}

#[test]
fn each_client_of_a_wild_crowd_shows_the_players_that_the_muxer_chose_where_they_stand() {
    run_a_wild_crowd(None, 240..480, 1);
    run_a_wild_crowd(Some(LIMITS), 0..480, 1);
}

#[test]
fn each_client_shows_the_newest_state_when_each_output_merges_ticks() {
    for merged in 2..=4 {
        run_a_wild_crowd(Some(LIMITS), 240..480, merged);
    }
}

fn run_a_wild_crowd(limits: Option<Limits>, outputs: Range<u64>, merged: u64) {
    let mut world = World::new(limits, outputs.start);
    let mut next = 1;
    for output in outputs {
        let is_quiet = output % 120 >= 100;
        world.start_output();
        for part in 0..merged {
            let players: Vec<EntityId> = world.players.keys().copied().collect();
            if part == 0 && (output == 0 || output == 240) {
                (next..next + 70).for_each(|subject| world.join(EntityId(subject)));
                next += 70;
            }
            if part == 0 && output == 360 {
                (20..next - 20).for_each(|subject| world.leave(EntityId(subject)));
            } else if !is_quiet {
                players.into_iter().for_each(|subject| world.act(subject));
            }
            world.step(merged);
        }
        world.deliver();
        world.assert_clients(output, output % 120 >= 100 + SLOWEST_INTERVAL);
    }
}

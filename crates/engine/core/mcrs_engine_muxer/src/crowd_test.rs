use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use glam::DVec3;
use mcrs_engine_tile_delta::{
    EntityEvent, SubjectEvent, TileDelta, TileDeltas, ViewerId, ViewerPart, WorldOutput,
    is_update_due,
};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_key::{EntityId, TILE_WIDTH, TileKey};
use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol::table::Decoded;
use mcrs_minecraft_protocol_clientbound::clientbound::{PositionPath, VecDelta};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::{self, ClientboundGamePacket};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::SHARED_FLAGS;
use mcrs_minecraft_protocol_field::{ByteAngle, Hand, SwingAnimationKind, position_delta};
use mcrs_minecraft_random::{Random, legacy::LegacyRandom};
use mcrs_minecraft_replication::{
    EntryBytes, PlayerData, PlayerEntryReport, PlayerSpawn, Pose, Recipients, ReplicationData,
    wire_id,
};
use mcrs_minecraft_replication_codec::EntityCodec;
use mcrs_minecraft_wire::{Decode, Encode, VarInt};
use mcrs_test_alloc::{CountingAllocator, allocations};
use uuid::Uuid;

use crate::crowd_grid::CrowdGrid;
use crate::muxer::Muxer;
use crate::shown_set::{ShownSet, Viewpoint};
use crate::view::View;

const RADIUS: u16 = 2;

const UPDATE_INTERVAL: u64 = 2;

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
    fn new(tick: u64) -> Self {
        Self {
            muxer: Muxer::new(EntityCodec::default(), TILE_WIDTH),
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
            held: EntryBytes::default(),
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
        let flags = MetadataEntry {
            index: SHARED_FLAGS,
            value: MetaDataValue::Byte(shared_flags.cast_signed()),
        };
        let mut changed = Vec::new();
        flags.encode(&mut changed).unwrap();
        let changed = EntryBytes::copy_of(&changed);
        let entries = PlayerData::Reported(PlayerEntryReport {
            held: if shared_flags == 0 {
                EntryBytes::default()
            } else {
                changed.clone()
            },
            changed,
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
            let shown = self.muxer.shown(ViewerId(viewer.0));
            let held: BTreeSet<i32> = shown.iter().map(|&subject| wire_id(subject).0).collect();
            let known: BTreeSet<i32> = client.entities.keys().copied().collect();
            assert_eq!(known, held, "tick {tick}: the entities of {viewer:?}");
            for &subject in shown {
                let entity = &client.entities[&wire_id(subject).0];
                let player = &self.players[&subject];
                assert_eq!(entity.shared_flags, player.shared_flags, "tick {tick}");
                if !entity.is_new {
                    assert_eq!(entity.swung, player.swung, "tick {tick}: {subject:?}");
                }
            }
            let settled = shown
                .iter()
                .filter(|&&subject| is_quiet || is_update_due(subject, tick));
            for &subject in settled {
                let entity = &client.entities[&wire_id(subject).0];
                assert_eq!(
                    Seen::new(entity.position, entity.yaw, entity.pitch),
                    Seen::of(&self.players[&subject].pose),
                    "tick {tick}: {viewer:?} sees {subject:?}"
                );
            }
        }
    }
}

#[test]
fn each_client_of_a_wild_crowd_shows_the_players_that_the_muxer_chose_where_they_stand() {
    run_a_wild_crowd(240..480, 1);
}

#[test]
fn each_client_shows_the_newest_state_when_each_output_merges_ticks() {
    for merged in 2..=4 {
        run_a_wild_crowd(240..480, merged);
    }
}

fn run_a_wild_crowd(outputs: Range<u64>, merged: u64) {
    let mut world = World::new(outputs.start);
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
        world.assert_clients(output, output % 120 >= 100 + UPDATE_INTERVAL);
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

struct Scatter {
    random: LegacyRandom,
    players: BTreeMap<EntityId, [f64; 3]>,
    grid: CrowdGrid,
    shown: ShownSet,
    viewpoint: Viewpoint,
}

impl Scatter {
    fn put(&mut self, subject: EntityId, [x, y, z]: [f64; 3], spread: f64) {
        let mut axis = |value: f64| value + (self.random.next_f64() * 2.0 - 1.0) * spread;
        let position = [axis(x), y, axis(z)];
        self.players.insert(subject, position);
        self.grid.place(subject, position);
    }

    fn check(&mut self) {
        let mut gained = Vec::new();
        self.shown
            .drop_out_of_reach(&self.grid, self.viewpoint, |_| {});
        self.shown
            .gain_in_reach(&self.grid, self.viewpoint, &mut gained);
        let [from_x, _, from_z] = self.viewpoint.position;
        let reach = f64::from(self.viewpoint.reach);
        for (&subject, &[x, _, z]) in &self.players {
            let distance = (x - from_x).hypot(z - from_z);
            let is_shown = self.shown.contains(subject);
            if Some(subject) == self.viewpoint.own || distance > reach + 8.0 {
                assert!(!is_shown, "{subject:?} at {distance}");
            } else if distance <= reach {
                assert!(is_shown, "{subject:?} at {distance}");
            }
        }
        let shown = self.shown.as_slice();
        assert!(
            shown
                .iter()
                .all(|subject| self.players.contains_key(subject))
        );
    }
}

#[test]
fn each_step_of_a_scattered_crowd_shows_what_a_full_filter_shows() {
    let spawn = [-3.0, 70.0, 5.0];
    for (players, spread, reach) in [(1500, 30.0, 24), (200, 300.0, 16), (40, 4.0, 128)] {
        let mut scatter = Scatter {
            random: LegacyRandom::new(1),
            players: BTreeMap::new(),
            grid: CrowdGrid::default(),
            shown: ShownSet::default(),
            viewpoint: Viewpoint {
                position: spawn,
                own: Some(EntityId(0)),
                reach,
            },
        };
        (0..players).for_each(|id| scatter.put(EntityId(id), spawn, spread));
        for step in 0..30 {
            for (subject, position) in scatter.players.clone() {
                scatter.put(subject, position, 3.0);
            }
            scatter.viewpoint.position = if step % 10 == 9 {
                [5000.0, 70.0, -5000.0]
            } else {
                spawn
            };
            scatter.check();
        }
        for id in (0..players).step_by(3).map(EntityId) {
            scatter.players.remove(&id);
            assert!(scatter.grid.remove(id));
            scatter.shown.remove(id);
        }
        scatter.check();
    }
}

#[test]
fn a_warm_move_of_the_crowd_and_of_the_viewer_allocates_nothing() {
    let mut grid = CrowdGrid::default();
    let mut shown = ShownSet::default();
    let mut gained = Vec::with_capacity(5000);
    for id in 0..2500 {
        let (x, z) = (id % 50, id / 50);
        grid.place(EntityId(id), [f64::from(x), 64.0, f64::from(z)]);
    }
    let mut round = || {
        let mut turnover = 0;
        for x in [10.0, 40.0] {
            grid.place(EntityId(0), [x, 64.0, 25.0]);
            let viewpoint = Viewpoint {
                position: [x, 64.0, 25.0],
                own: Some(EntityId(0)),
                reach: 24,
            };
            gained.clear();
            shown.drop_out_of_reach(&grid, viewpoint, |_| turnover += 1);
            shown.gain_in_reach(&grid, viewpoint, &mut gained);
            turnover += gained.len();
        }
        turnover
    };
    round();
    round();

    let before = allocations();
    let turnover = round();
    let spent = allocations() - before;

    assert!(turnover > 0, "the warm round must gain and drop subjects");
    assert_eq!(spent, 0);
}

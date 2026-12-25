use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_engine_crowd::Limits;
use mcrs_engine_link::Placement;
use mcrs_minecraft_engine_bridge::SessionConnection;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_edge::MuxerPlacement;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{PositionPath, VecDelta};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_protocol_field::position_delta;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::host_app::{self, PlayServer, sent_to};
use crate::mock_connection;
use crate::packet_viewer::PacketViewer;

const SLOWEST_UPDATE_TICKS: usize = 8;

const FILL_TICKS: usize = 40;

#[derive(Default)]
struct ClientModel {
    own_id: i32,
    profiles: FxHashSet<Uuid>,
    listed: FxHashSet<Uuid>,
    entities: FxHashMap<i32, DVec3>,
    uuids: FxHashMap<i32, Uuid>,
}

impl ClientModel {
    fn apply(&mut self, packet: ClientboundGamePacket<'_>) {
        match packet {
            ClientboundGamePacket::ClientboundPlayerInfoUpdate(update) => {
                for entry in update.entries.iter() {
                    let uuid = entry.player_uuid;
                    if update.actions.add_player() {
                        self.profiles.insert(uuid);
                    }
                    assert!(
                        self.profiles.contains(&uuid),
                        "an update for {uuid}, an entry that the client does not have"
                    );
                    if update.actions.update_listed() && entry.listed {
                        self.listed.insert(uuid);
                    } else if update.actions.update_listed() {
                        self.listed.remove(&uuid);
                    }
                }
            }
            ClientboundGamePacket::ClientboundPlayerInfoRemove(remove) => {
                for uuid in remove.players {
                    self.profiles.remove(&uuid);
                    self.listed.remove(&uuid);
                }
            }
            ClientboundGamePacket::ClientboundAddEntity(add) => {
                assert_ne!(add.id.0, self.own_id, "the viewer gets a spawn of itself");
                assert!(
                    self.profiles.contains(&add.uuid),
                    "the spawn of {} comes before its profile entry",
                    add.uuid
                );
                self.entities.insert(add.id.0, add.pos);
                self.uuids.insert(add.id.0, add.uuid);
            }
            ClientboundGamePacket::ClientboundRemoveEntities(remove) => {
                for id in remove.entity_ids {
                    self.entities.remove(&id.0);
                }
            }
            ClientboundGamePacket::ClientboundEntityPositionSync(sync) => {
                if let (Some(pos), PositionPath::Linear(to)) =
                    (self.entities.get_mut(&sync.entity_id.0), sync.position)
                {
                    *pos = to;
                }
            }
            ClientboundGamePacket::ClientboundMoveEntityPos(step) => {
                self.step(step.entity_id, &step.delta);
            }
            ClientboundGamePacket::ClientboundMoveEntityPosRot(step) => {
                self.step(step.entity_id, &step.delta);
            }
            _ => {}
        }
    }

    fn step(&mut self, id: VarInt, delta: &VecDelta) {
        let &VecDelta::Linear(delta) = delta else {
            panic!("a player moves in one step");
        };
        if let Some(pos) = self.entities.get_mut(&id.0) {
            *pos = position_delta::decode(*pos, delta);
        }
    }

    fn position_of(&self, uuid: Uuid) -> Option<DVec3> {
        self.uuids
            .iter()
            .find(|(_, seen)| **seen == uuid)
            .and_then(|(id, _)| self.entities.get(id).copied())
    }
}

struct Viewer {
    packets: PacketViewer,
    client: ClientModel,
    received_bytes: usize,
}

impl Viewer {
    fn new(own_id: i32) -> Self {
        Self {
            packets: PacketViewer::new(),
            client: ClientModel {
                own_id,
                ..ClientModel::default()
            },
            received_bytes: 0,
        }
    }

    fn receive(&mut self, payloads: Vec<PacketPayload>) {
        self.received_bytes +=
            self.packets
                .receive(payloads.into_iter().filter(is_entity_packet), |packet| {
                    self.client.apply(packet);
                });
    }
}

fn is_entity_packet(data: &PacketPayload) -> bool {
    matches!(
        data,
        PacketPayload::PlayerInfo(_) | PacketPayload::Replication(_)
    )
}

struct Scene {
    server: PlayServer,
    anchors: Vec<Entity>,
    uuids: Vec<Uuid>,
    viewers: Vec<Viewer>,
}

impl Scene {
    fn two_players() -> Self {
        Self::crowd(2, 2)
    }

    fn crowd(players: usize, viewers: usize) -> Self {
        Self::crowd_with(players, viewers, Placement::Inline, None)
    }

    fn crowd_with(
        players: usize,
        viewers: usize,
        muxer: Placement,
        limits: Option<Limits>,
    ) -> Self {
        let mut app = host_app::make_host_app();
        if let Some(limits) = limits {
            app.insert_resource(limits);
        }
        app.insert_resource(MuxerPlacement(muxer));
        let mut server = PlayServer::start(app, &[], 0);
        let uuids: Vec<Uuid> = (0..players).map(|_| Uuid::new_v4()).collect();
        let dim = server.dim;
        let anchors: Vec<Entity> = uuids
            .iter()
            .enumerate()
            .map(|(index, &uuid)| server.admit(dim, uuid, &format!("Player{index}")))
            .collect();
        let viewers = anchors[..viewers]
            .iter()
            .map(|&anchor| {
                let session = server.session_of(anchor).unwrap();
                Viewer::new(mcrs_minecraft_engine_player_state::player_network_id(
                    session,
                ))
            })
            .collect();
        let mut scene = Self {
            server,
            anchors,
            uuids,
            viewers,
        };
        scene.tick(3);
        scene
    }

    fn tick(&mut self, n: usize) {
        let packets = self.server.ticks_all(n);
        for (viewer, &anchor) in self.viewers.iter_mut().zip(&self.anchors) {
            let Some(session) = self.server.session_of(anchor) else {
                continue;
            };
            viewer.receive(sent_to(session, packets.clone()));
        }
    }

    fn disconnect(&mut self, index: usize) {
        let world = self.server.app.world_mut();
        let connection = world
            .get::<SessionConnection>(self.anchors[index])
            .unwrap()
            .entity();
        let (raw, _frames) = mock_connection::make_mock_raw_connection();
        world
            .entity_mut(connection)
            .insert(ServerSideConnection { raw: Box::new(raw) })
            .remove::<ServerSideConnection>();
    }

    fn place(&mut self, index: usize, translation: DVec3) {
        let player = self.server.player(self.anchors[index]);
        self.server
            .world()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = translation;
    }

    fn position(&mut self, index: usize) -> DVec3 {
        let player = self.server.player(self.anchors[index]);
        self.server
            .world()
            .get::<Transform>(player)
            .unwrap()
            .translation
    }

    fn place_second(&mut self, translation: DVec3) {
        self.place(1, translation);
        self.tick(1);
    }

    fn first_sees_second_at(&self) -> Option<DVec3> {
        self.viewers[0].client.position_of(self.uuids[1])
    }

    fn shown_at(&self, at: &[DVec3]) -> usize {
        let client = &self.viewers[0].client;
        self.uuids
            .iter()
            .zip(at)
            .filter(|(uuid, at)| {
                client
                    .position_of(**uuid)
                    .is_some_and(|seen| seen.distance(**at) < 1e-3)
            })
            .count()
    }
}

#[test]
fn a_player_that_walks_away_moves_on_the_client_and_is_removed_out_of_range() {
    for muxer in [Placement::Inline, Placement::Thread] {
        walk_away(muxer);
    }
}

fn walk_away(muxer: Placement) {
    let mut scene = Scene::crowd_with(2, 2, muxer, None);
    assert!(
        scene.viewers[1]
            .client
            .position_of(scene.uuids[0])
            .is_some(),
        "{muxer:?}: the second player sees the first"
    );
    let start = scene.first_sees_second_at().unwrap();

    for step in 1..=20 {
        let target = start + DVec3::new(2.3 * f64::from(step), 0.0, 0.0);
        scene.place_second(target);
        scene.tick(SLOWEST_UPDATE_TICKS - 1);
        let seen = scene.first_sees_second_at().unwrap();
        assert!(
            seen.distance(target) < 1e-3,
            "{muxer:?}, step {step}: the client shows the walker at {seen}, the server has {target}"
        );
    }
    let jumped = start + DVec3::new(60.0, 0.0, 0.0);
    scene.place_second(jumped);
    scene.tick(SLOWEST_UPDATE_TICKS - 1);
    assert!(
        scene.first_sees_second_at().unwrap().distance(jumped) < 1e-3,
        "a jump of more than 8 blocks lands where the server has the walker"
    );

    scene.place_second(start + DVec3::new(300.0, 0.0, 0.0));

    assert_eq!(scene.first_sees_second_at(), None);
}

#[test]
fn a_crowd_is_listed_with_no_cap_and_shown_up_to_the_limit() {
    a_crowd_lists_every_player_and_costs_nothing_once_it_stands_still();
    a_crowd_past_the_limit_shows_at_most_the_limit_and_moves_each_player_it_shows();
}

fn a_crowd_lists_every_player_and_costs_nothing_once_it_stands_still() {
    let players = 90;
    let mut scene = Scene::crowd(players, 1);
    scene.tick(FILL_TICKS);

    let client = &scene.viewers[0].client;
    assert_eq!(
        (client.profiles.len(), client.listed.len()),
        (players, players),
        "PLIST-SCP-002: the client lists every player, with no cap"
    );

    let settled = scene.viewers[0].received_bytes;
    scene.tick(4 * SLOWEST_UPDATE_TICKS);
    assert_eq!(
        scene.viewers[0].received_bytes - settled,
        0,
        "players that neither move nor change send no entity or player list bytes"
    );
}

#[test]
fn a_player_that_disconnects_leaves_the_player_list_of_its_viewers() {
    let mut scene = Scene::two_players();
    assert!(scene.viewers[0].client.listed.contains(&scene.uuids[1]));

    scene.disconnect(1);
    scene.tick(2);

    assert!(!scene.viewers[0].client.profiles.contains(&scene.uuids[1]));
    assert_eq!(scene.first_sees_second_at(), None);
}

fn a_crowd_past_the_limit_shows_at_most_the_limit_and_moves_each_player_it_shows() {
    let limits = Limits::default();
    let limit = limits.shown;
    let players = limit + 20;
    let mut scene = Scene::crowd_with(players, 1, Placement::Inline, Some(limits));
    let origin = scene.position(0);
    for index in 1..players {
        let tile = (index % 7) as f64 - 3.0;
        scene.place(index, origin + DVec3::new(32.0 * tile, 0.0, 0.0));
    }
    scene.tick(FILL_TICKS);
    let shown = scene.viewers[0].client.entities.len();
    assert!(
        (limit * 4 / 5..=limit).contains(&shown),
        "the client shows {shown} of {players} players"
    );

    let start: Vec<DVec3> = (0..players).map(|index| scene.position(index)).collect();
    for step in 1..=SLOWEST_UPDATE_TICKS {
        for (index, start) in start.iter().enumerate().skip(1) {
            scene.place(index, *start + DVec3::new(0.0, 0.0, 0.25 * step as f64));
        }
        scene.tick(1);
    }
    assert_eq!(
        scene.shown_at(&start),
        0,
        "every player that the client shows moved"
    );

    let exact = |scene: &mut Scene| {
        let at: Vec<DVec3> = (0..players).map(|index| scene.position(index)).collect();
        scene.shown_at(&at)
    };
    scene.tick(2);
    assert!(
        exact(&mut scene) >= 31,
        "the nearest band shows its players where they are within 2 ticks"
    );
    scene.tick(SLOWEST_UPDATE_TICKS);
    assert_eq!(
        exact(&mut scene),
        scene.viewers[0].client.entities.len(),
        "each band shows its players where they stopped"
    );
}

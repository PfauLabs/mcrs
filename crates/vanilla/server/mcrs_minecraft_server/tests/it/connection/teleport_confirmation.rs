use bevy_app::Last;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use bevy_math::DVec3;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_edge::MuxerLink;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_host::WorldClockHostPlugin;
use mcrs_minecraft_engine_player_state::{Arrival, PlayerRequest};
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundMovePlayerPos,
};

use mcrs_voxel::ColumnPos;

use crate::host_app::{self, PlayServer, label_of, sent_to};
use crate::support::{row, rows_hold};
use crate::world::world_server::{OVERWORLD, WorldServer, lockstep_tick, wait_for_generation};

#[derive(Resource, Default)]
struct Captured(Vec<OutboundPlayerPacket>);

fn capture(mut packets: MessageReader<OutboundPlayerPacket>, mut captured: ResMut<Captured>) {
    captured.0.extend(packets.read().cloned());
}

struct Client {
    server: PlayServer,
    anchor: Entity,
    login: ClientboundPlayerPosition,
}

impl Client {
    fn join() -> Self {
        let mut app = host_app::make_host_app();
        app.add_plugins(WorldClockPlugin);
        app.insert_resource(AdvanceTime(false));
        app.add_plugins(WorldClockHostPlugin);
        let mut server = PlayServer::start(app, &[], 0);
        let dim = server.dim;
        let sub_app = host_app::sub_app(&mut server.app, dim);
        sub_app.init_resource::<Captured>();
        sub_app.add_systems(Last, capture);
        let (anchor, _) = server.join(Uuid::from_u128(1), "Client");
        server.load(anchor);
        let mut client = Self {
            server,
            anchor,
            login: ClientboundPlayerPosition {
                teleport_id: VarInt(0),
                position: DVec3::ZERO,
                velocity: DVec3::ZERO,
                look: Look::default(),
                flags: RelativeFlags::default(),
            },
        };
        let [login] = client.positions().try_into().unwrap();
        client.login = login;
        client
    }

    fn packets(&mut self) -> Vec<PacketPayload> {
        let session = self.server.session_of(self.anchor).unwrap();
        std::mem::take(&mut self.server.world().resource_mut::<Captured>().0)
            .into_iter()
            .filter(|packet| matches!(packet.target, PacketTarget::SinglePlayer(s) if s == session))
            .map(|packet| packet.data)
            .collect()
    }

    fn positions(&mut self) -> Vec<ClientboundPlayerPosition> {
        self.packets()
            .into_iter()
            .filter_map(|packet| match packet {
                PacketPayload::PlayerPosition(position) => Some(position),
                _ => None,
            })
            .collect()
    }

    fn disconnect(&mut self) -> Option<String> {
        self.packets().into_iter().find_map(|packet| match packet {
            PacketPayload::Disconnect { reason, .. } => Some(format!("{reason:?}")),
            _ => None,
        })
    }

    fn position(&mut self) -> DVec3 {
        let player = self.server.player(self.anchor);
        self.server
            .world()
            .get::<Transform>(player)
            .unwrap()
            .translation
    }

    fn accept(&mut self, id: i32, at: DVec3) {
        self.server.send(
            self.anchor,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: at.into(),
                look: Look::default(),
            },
        );
    }

    fn step(&mut self, to: DVec3) {
        self.server.send(
            self.anchor,
            &ServerboundMovePlayerPos {
                position: to.into(),
                flags: MoveFlags::new().with_on_ground(true),
            },
        );
    }

    fn step_applies(&mut self) -> bool {
        let to = self.position() + DVec3::X;
        self.step(to);
        self.position() == to
    }
}

fn an_accept_of_another_id_confirms_nothing_and_keeps_the_client() {
    let mut client = Client::join();
    let destination = client.login.position;
    assert_eq!(client.login.teleport_id.0, 1, "TP-CONFIRM-ID-001");

    client.accept(1001, destination);
    assert!(
        !client.step_applies(),
        "TP-CONFIRM-ACC-002: an id never sent"
    );
    assert_eq!(client.position(), destination, "TP-CONFIRM-MOV-001");

    client.server.ticks(client.anchor, 21);
    client.step(destination + DVec3::X);
    let [resend] = client.positions().try_into().unwrap();
    assert_eq!(resend.teleport_id.0, 2, "TP-CONFIRM-ID-002");
    client.accept(1, destination);
    assert!(
        !client.step_applies(),
        "TP-CONFIRM-ACC-002: an id that a resend replaced"
    );

    client.accept(2, destination);
    assert!(
        client.step_applies(),
        "TP-CONFIRM-ACC-001, TP-CONFIRM-MOV-002"
    );
    assert_eq!(client.disconnect(), None, "TP-CONFIRM-ACC-002");
}

fn without_a_move_nothing_is_resent_and_the_client_stays() {
    let mut client = Client::join();
    client.server.ticks(client.anchor, 100);
    assert!(client.positions().is_empty(), "TP-CONFIRM-RES-001");
    assert!(
        client
            .server
            .player_in(client.server.dim, client.anchor)
            .is_some(),
        "TP-CONFIRM-RES-005"
    );
}

fn a_move_resends_the_pending_teleport_each_21_ticks() {
    let mut client = Client::join();
    let destination = client.login.position;
    let away = destination + DVec3::new(3.0, 0.0, 0.0);
    let mut resent = Vec::new();
    for tick in 0..80 {
        client.server.queue(
            client.anchor,
            &ServerboundMovePlayerPos {
                position: away.into(),
                flags: MoveFlags::new().with_on_ground(true),
            },
        );
        client.server.ticks(client.anchor, 1);
        resent.extend(client.positions().into_iter().map(|resend| (tick, resend)));
    }

    let ids: Vec<_> = resent
        .iter()
        .map(|(_, resend)| resend.teleport_id.0)
        .collect();
    assert_eq!(ids, [2, 3, 4], "TP-CONFIRM-RES-002, TP-CONFIRM-ID-002");
    let gaps: Vec<_> = resent
        .windows(2)
        .map(|pair| pair[1].0 - pair[0].0)
        .collect();
    assert_eq!(gaps, [21, 21], "TP-CONFIRM-RES-003, TP-CONFIRM-RES-006");
    for (_, resend) in resent {
        assert_eq!(resend.position, destination, "TP-CONFIRM-RES-004");
        assert_eq!(
            (resend.velocity, resend.flags),
            (DVec3::ZERO, RelativeFlags::default()),
            "TP-CONFIRM-RES-006: zero velocity, no relative flags"
        );
    }
    assert_eq!(client.position(), destination, "TP-CONFIRM-MOV-001");
}

fn an_accept_away_from_the_destination_gets_a_correction_each_time() {
    let mut client = Client::join();
    let destination = client.login.position;

    client.accept(1, destination + DVec3::new(5.0, 0.0, 0.0));
    let [first] = client.positions().try_into().unwrap();
    assert_eq!(
        (first.teleport_id.0, first.position),
        (2, destination),
        "TP-CONFIRM-ACC-004, TP-CONFIRM-ID-002"
    );
    assert_eq!(client.position(), destination);
    assert!(!client.step_applies(), "TP-CONFIRM-ACC-007");

    client.accept(2, destination + DVec3::new(1000.0, 0.0, 0.0));
    let [second] = client.positions().try_into().unwrap();
    assert_eq!(
        (second.teleport_id.0, second.position),
        (3, destination),
        "TP-CONFIRM-ACC-008: no interval between corrections"
    );

    client.accept(3, destination);
    assert!(client.step_applies(), "TP-CONFIRM-ACC-007");
}

fn an_accept_of_the_newest_id_with_nothing_pending_disconnects() {
    let mut client = Client::join();
    let destination = client.login.position;
    client.accept(1, destination);
    assert_eq!(client.disconnect(), None);

    client.accept(1, destination);
    let reason = client
        .disconnect()
        .expect("TP-CONFIRM-ACC-005: a disconnect");
    assert!(
        reason.contains("multiplayer.disconnect.invalid_player_movement"),
        "TP-CONFIRM-ACC-005: {reason}"
    );
}

fn an_accept_of_an_id_never_sent_with_nothing_pending_keeps_the_client() {
    let mut client = Client::join();
    let destination = client.login.position;
    client.accept(1, destination);
    client.accept(1001, destination);
    assert_eq!(client.disconnect(), None, "TP-CONFIRM-ACC-006");
    assert!(client.step_applies());
}

#[test]
fn a_teleport_is_confirmed_resent_and_corrected_by_the_ids_the_client_accepts() {
    let cases: [(&str, fn()); 6] = [
        (
            "an accept of another id confirms nothing and keeps the client",
            an_accept_of_another_id_confirms_nothing_and_keeps_the_client,
        ),
        (
            "without a move nothing is resent and the client stays",
            without_a_move_nothing_is_resent_and_the_client_stays,
        ),
        (
            "a move resends the pending teleport each 21 ticks",
            a_move_resends_the_pending_teleport_each_21_ticks,
        ),
        (
            "an accept away from the destination gets a correction each time",
            an_accept_away_from_the_destination_gets_a_correction_each_time,
        ),
        (
            "an accept of the newest id with nothing pending disconnects",
            an_accept_of_the_newest_id_with_nothing_pending_disconnects,
        ),
        (
            "an accept of an id never sent with nothing pending keeps the client",
            an_accept_of_an_id_never_sent_with_nothing_pending_keeps_the_client,
        ),
    ];
    let mut failed = Vec::new();
    for (name, case) in cases {
        row(&mut failed, name, case);
    }
    rows_hold(failed);
}

struct FallingClient {
    server: PlayServer,
    anchor: Entity,
    session: PlayerSession,
    columns: Vec<ColumnPos>,
    position: DVec3,
}

impl FallingClient {
    fn join(position: DVec3) -> Self {
        let app = WorldServer::default().start();
        let dim = label_of(&app, OVERWORLD);
        let mut server = PlayServer { app, dim };
        wait_for_generation(&mut server.app, dim);
        let anchor = host_app::admit(
            &mut server.app,
            dim,
            &host_app::Arrival {
                uuid: Uuid::from_u128(1),
                name: "Falling",
                position,
                view_distance: 2,
            },
        );
        let session = server.session_of(anchor).unwrap();
        Self {
            server,
            anchor,
            session,
            columns: Vec::new(),
            position,
        }
    }

    fn has_ground(&self) -> bool {
        let block = self.position.floor().as_ivec3();
        self.columns
            .contains(&ColumnPos::new(block.x >> 4, block.z >> 4))
    }

    fn tick(&mut self) {
        self.server
            .app
            .world_mut()
            .resource_mut::<MuxerLink>()
            .acknowledge_batch(self.session, 64.0);
        let packets = lockstep_tick(&mut self.server.app, self.server.dim);
        for packet in sent_to(self.session, packets) {
            match packet {
                PacketPayload::ChunkLoad { column, .. } => self.columns.push(column),
                PacketPayload::ChunkUnload(gone) => self
                    .columns
                    .retain(|column| *column != ColumnPos::new(gone.x, gone.z)),
                PacketPayload::PlayerPosition(teleport) => {
                    self.position = teleport.position;
                    self.server.queue(
                        self.anchor,
                        &ServerboundAcceptTeleportation {
                            teleport_id: teleport.teleport_id,
                            position: teleport.position.into(),
                            look: Look::default(),
                        },
                    );
                }
                _ => {}
            }
        }
        if !self.has_ground() {
            self.position.y -= 1.0;
        }
        self.server.queue(
            self.anchor,
            &ServerboundMovePlayerPos {
                position: self.position.into(),
                flags: MoveFlags::new(),
            },
        );
    }

    fn teleport(&mut self, to: DVec3) {
        let player = self.server.player(self.anchor);
        self.server.world().write_message(PlayerRequest::place(
            player,
            Arrival::absolute(Transform::from_translation(to)),
        ));
        self.tick();
    }

    fn land(&mut self) -> [DVec3; 2] {
        for _ in 0..200 {
            self.tick();
            if self.has_ground() {
                break;
            }
        }
        assert!(self.has_ground(), "the column never came");
        for _ in 0..5 {
            self.tick();
        }
        let player = self.server.player(self.anchor);
        let on_the_server = self.server.world().get::<Transform>(player).unwrap();
        [on_the_server.translation, self.position]
    }
}

#[test]
fn a_client_without_the_column_of_the_destination_does_not_fall_through_it() {
    let start = DVec3::new(8.5, 100.0, 8.5);
    let mut client = FallingClient::join(start);
    client.land();
    client.server.load(client.anchor);
    client.tick();

    let far = DVec3::new(3000.5, 100.0, 200.5);
    client.teleport(far);
    assert_eq!(client.land(), [far; 2], "TP-CONFIRM-DST-001");

    let farther = far + DVec3::X * 3000.0;
    let next_to_it = farther + DVec3::X * 20.0;
    client.teleport(farther);
    client.teleport(next_to_it);
    assert_eq!(client.land(), [next_to_it; 2], "TP-CONFIRM-DST-003");
}

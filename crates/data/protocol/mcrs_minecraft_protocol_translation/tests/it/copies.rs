use mcrs_minecraft_protocol::nbt::Budget;
use std::borrow::Cow;

use glam::DVec3;
use mcrs_minecraft_boss_bar::{BossBarColor, BossBarFlags, BossBarLook, BossBarStyle};
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_shape::SHAPES_774;
use mcrs_minecraft_item_stack_wire::add_lengths;
use mcrs_minecraft_map_decoration::map_decoration_type_keys::MapDecorationType;
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::frame::{
    FrameTransform, PacketFrame, Subjects, TransformFault, TransformSelector, Translated,
};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::wire::WireId;
use mcrs_minecraft_protocol::{
    EndpointProfile, PROTOCOL_1_21_6, PROTOCOL_1_21_7, PROTOCOL_1_21_9, PROTOCOL_1_21_11,
    PROTOCOL_26_1,
};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    BossBarOperation, ClientboundBossEvent, ClientboundClearTitles, ClientboundEntityPositionSync,
    ClientboundMapItemData, ClientboundMoveEntityPos, ClientboundMoveEntityPosRot,
    ClientboundMoveEntityRot, ClientboundPlayerPosition, ClientboundRotateHead,
    ClientboundSetEntityMotion, ClientboundSetPlayerTeam, ClientboundSetSubtitleText,
    ClientboundSetTitleText, ClientboundSetTitlesAnimation, ClientboundSound,
    ClientboundSoundEntity, ClientboundStopSound, PositionPath, VecDelta,
};
use mcrs_minecraft_protocol_clientbound::packet_ids::v771 as clientbound_v771;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772 as clientbound_v772;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773 as clientbound_v773;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774 as clientbound_v774;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_clientbound::{MapArea, MapDecoration, MapRegion};
use mcrs_minecraft_protocol_field::{ByteAngle, LpVec3};
use mcrs_minecraft_protocol_serverbound::packet_ids::v774 as serverbound_v774;
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{Selector, Transform};
use mcrs_minecraft_protocol_translation_core::{Counters, put_raw};
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_sound::{Sound, SoundCategory, SoundPosition};
use mcrs_minecraft_team::{
    CollisionRule, NameTagVisibility, TeamAction, TeamOptions, TeamSettings,
};
use mcrs_minecraft_text::{HoverEvent, ItemHover, NamedColor, RawText, Text};
use mcrs_minecraft_wire::{Decode, Encode, VarInt, VarLong};

use crate::capture::{CAPTURE, records_of, split};
use crate::pipeline::{registry_id, spawn};

type Packet = (i32, Vec<u8>);

pub(crate) const LOGIN: usize = 2;
pub(crate) const CONFIGURATION: usize = 3;
pub(crate) const PLAY: usize = 4;

struct Copies {
    queue: Transform,
    writer: Transform,
    reader: Transform,
    received: Vec<Packet>,
    buffers: TranslationBuffers,
}

impl Copies {
    fn joined(protocol: i32, edit: impl Fn(&[u8]) -> Vec<u8>) -> Self {
        let transform = Selector::default()
            .select(EndpointProfile::of(protocol).unwrap())
            .unwrap();
        let mut copies = Self {
            queue: transform.clone(),
            writer: transform.clone(),
            reader: transform,
            received: Vec::new(),
            buffers: TranslationBuffers::default(),
        };
        let join = CAPTURE.iter().filter(|record| record.clientbound);
        for record in join.clone().filter(|record| record.state == LOGIN) {
            copies.send(&record.packet);
        }
        copies
            .receive(serverbound_v774::login_serverbound::LOGIN_ACKNOWLEDGED, &[])
            .unwrap();
        copies.configure(edit);
        copies
    }

    fn configure(&mut self, edit: impl Fn(&[u8]) -> Vec<u8>) {
        let join = CAPTURE.iter().filter(|record| record.clientbound);
        for record in join.clone().filter(|record| record.state == CONFIGURATION) {
            self.send(&edit(&record.packet));
        }
        self.receive(
            serverbound_v774::configuration_serverbound::FINISH_CONFIGURATION,
            &[],
        )
        .unwrap();
        let login = join.clone().find(|record| record.state == PLAY).unwrap();
        assert_eq!(
            split(&login.packet).0,
            clientbound_v778::play_clientbound::LOGIN
        );
        self.send(&login.packet);
    }

    fn send(&mut self, packet: &[u8]) -> Vec<Packet> {
        self.send_about(packet, Subjects::Any)
    }

    fn send_about(&mut self, packet: &[u8], subjects: Subjects) -> Vec<Packet> {
        let mut queued = BytesMut::new();
        let records = match self
            .queue
            .outbound(packet, subjects, &mut queued, &mut self.buffers)
            .unwrap()
        {
            Translated::Unchanged => vec![packet.to_vec()],
            Translated::Written => records_of(&queued)
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect(),
        };
        assert!(
            subjects != Subjects::Players || records.iter().all(|record| split(record).0 >= 0),
            "no record of a player waits for the state of its session"
        );
        if let Some(fact) = self.queue.take_inbound_fact() {
            self.reader.apply_inbound_fact(fact);
        }
        let mut wire = Vec::new();
        for record in records {
            let mut sent = BytesMut::new();
            match self
                .writer
                .frame(&record, &mut sent, &mut self.buffers)
                .unwrap()
            {
                Translated::Unchanged => wire.push(owned(&record)),
                Translated::Written => wire.extend(records_of(&sent).into_iter().map(owned)),
            }
        }
        if let Some(fact) = self.queue.take_outbound_fact() {
            self.writer.apply_outbound_fact(fact).unwrap();
        }
        assert!(
            wire.iter().all(|(id, _)| *id >= 0),
            "only client packets reach the socket"
        );
        self.received.extend(wire.iter().cloned());
        wire
    }

    fn counters(&self) -> Counters {
        let mut counters = self.queue.tally();
        counters.add(self.writer.tally());
        counters
    }

    fn receive(&mut self, id: i32, body: &[u8]) -> Result<Vec<Packet>, TransformFault> {
        let frame = PacketFrame {
            id,
            body: Bytes::copy_from_slice(body),
        };
        let mut out = Vec::new();
        Ok(
            match self.reader.inbound(&frame, &mut out, &mut self.buffers)? {
                Translated::Unchanged => vec![(id, body.to_vec())],
                Translated::Written => out
                    .into_iter()
                    .map(|frame| (frame.id, frame.body.to_vec()))
                    .collect(),
            },
        )
    }

    fn sent_key(&self, protocol: i32, registry: &str, key: &str) -> i32 {
        let data = registry_data_id(protocol);
        self.received
            .iter()
            .filter(|(id, _)| *id == data)
            .filter_map(|(_, body)| {
                let packet = registry_data(body);
                (packet.registry == registry)
                    .then(|| packet.entries.iter().position(|entry| entry.id == key))
            })
            .next_back()
            .flatten()
            .map_or_else(
                || panic!("the client got no {key} in {registry}"),
                |at| i32::try_from(at).unwrap(),
            )
    }
}

fn registry_data_id(protocol: i32) -> i32 {
    match protocol {
        PROTOCOL_26_1 => clientbound_v775::configuration_clientbound::REGISTRY_DATA,
        PROTOCOL_1_21_11 => clientbound_v774::configuration_clientbound::REGISTRY_DATA,
        PROTOCOL_1_21_9 => clientbound_v773::configuration_clientbound::REGISTRY_DATA,
        other => panic!("no registry data id for protocol {other}"),
    }
}

fn owned(packet: &[u8]) -> Packet {
    let (id, body) = split(packet);
    (id, body.to_vec())
}

fn registry_data(mut body: &[u8]) -> ClientboundRegistryData<'_> {
    ClientboundRegistryData::decode(&mut body).unwrap()
}

fn var(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

fn var_long(value: i64) -> Vec<u8> {
    let mut out = Vec::new();
    VarLong(value).encode(&mut out).unwrap();
    out
}

fn string(text: &str) -> Vec<u8> {
    [
        var(i32::try_from(text.len()).unwrap()),
        text.as_bytes().to_vec(),
    ]
    .concat()
}

fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    [var(id), body.to_vec()].concat()
}

fn stack(item: i32, added: &[(i32, Vec<u8>)]) -> Vec<u8> {
    let mut out = [
        var(1),
        var(item),
        var(i32::try_from(added.len()).unwrap()),
        var(0),
    ]
    .concat();
    for (kind, value) in added {
        out.extend(var(*kind));
        out.extend(value);
    }
    out
}

fn item(protocol: i32, key: &str) -> i32 {
    registry_id(protocol, "minecraft:item", key)
}

fn component(protocol: i32, key: &str) -> i32 {
    registry_id(protocol, "minecraft:data_component_type", key)
}

#[test]
fn a_bounce_disc_in_a_container_names_the_bounce_song_like_the_same_disc_on_the_cursor() {
    let mut copies = Copies::joined(PROTOCOL_26_1, <[u8]>::to_vec);
    let song = copies.sent_key(PROTOCOL_26_1, "minecraft:jukebox_song", "minecraft:bounce");
    let disc = stack(item(778, "minecraft:music_disc_bounce"), &[]);
    let expected = stack(
        item(775, "minecraft:music_disc_13"),
        &[(component(775, "minecraft:jukebox_playable"), var(song + 1))],
    );

    let cursor = copies.send(&packet(
        clientbound_v778::play_clientbound::SET_CURSOR_ITEM,
        &disc,
    ));
    assert_eq!(
        cursor,
        [(
            clientbound_v775::play_clientbound::SET_CURSOR_ITEM,
            expected.clone()
        )]
    );

    let slot =
        |stack: &[u8]| [var(0), var(1), 5i16.to_be_bytes().to_vec(), stack.to_vec()].concat();
    let container = copies.send(&packet(
        clientbound_v778::play_clientbound::CONTAINER_SET_SLOT,
        &slot(&disc),
    ));
    assert_eq!(
        container,
        [(
            clientbound_v775::play_clientbound::CONTAINER_SET_SLOT,
            slot(&expected)
        )]
    );
}

#[test]
fn a_creative_stack_with_a_holder_by_key_reads_like_the_same_holder_by_id() {
    let mut copies = Copies::joined(PROTOCOL_1_21_11, <[u8]>::to_vec);
    let cases = [
        (
            "minecraft:music_disc_13",
            "minecraft:jukebox_playable",
            "minecraft:jukebox_song",
            "minecraft:13",
        ),
        (
            "minecraft:goat_horn",
            "minecraft:instrument",
            "minecraft:instrument",
            "minecraft:ponder_goat_horn",
        ),
        (
            "minecraft:iron_ingot",
            "minecraft:provides_trim_material",
            "minecraft:trim_material",
            "minecraft:iron",
        ),
    ];
    let slot = serverbound_v774::play_serverbound::SET_CREATIVE_MODE_SLOT;
    let creative = |item_key: &str, component_key: &str, holder: Vec<u8>| {
        let bare = stack(
            item(774, item_key),
            &[(component(774, component_key), holder)],
        );
        let mut out = 7i16.to_be_bytes().to_vec();
        add_lengths(&SHAPES_774, &bare, &mut out, &mut Budget::default()).unwrap();
        out
    };
    let mut by_ids = Vec::new();
    for (item_key, component_key, registry, key) in cases {
        let at = copies.sent_key(PROTOCOL_1_21_11, registry, key);
        let holder = [vec![1], var(at + 1)].concat();
        let by_id = copies
            .receive(slot, &creative(item_key, component_key, holder))
            .unwrap();
        assert_eq!(by_id.len(), 1, "{component_key}");
        assert_eq!(
            by_id[0].0,
            serverbound_v778::play_serverbound::SET_CREATIVE_MODE_SLOT
        );
        by_ids.push(by_id);
    }
    for ((item_key, component_key, _, key), by_id) in cases.into_iter().zip(by_ids) {
        let holder = [vec![0], string(key)].concat();
        let by_key = copies.receive(slot, &creative(item_key, component_key, holder));
        assert_eq!(by_key, Ok(by_id), "{component_key}");
    }
}

#[test]
fn an_attack_after_the_change_to_spectator_mode_spectates_the_entity() {
    let mut copies = Copies::joined(PROTOCOL_1_21_11, <[u8]>::to_vec);
    let attack = [var(5), var(1), vec![0]].concat();
    let interact = serverbound_v774::play_serverbound::INTERACT;
    assert_eq!(
        copies.receive(interact, &attack),
        Ok(vec![(serverbound_v778::play_serverbound::ATTACK, var(5))])
    );

    let spectator = [vec![3], 3.0f32.to_be_bytes().to_vec()].concat();
    copies.send(&packet(
        clientbound_v778::play_clientbound::GAME_EVENT,
        &spectator,
    ));
    assert_eq!(
        copies.receive(interact, &attack),
        Ok(vec![(
            serverbound_v778::play_serverbound::SPECTATOR_ACTION,
            var(6)
        )])
    );
}

fn teleport(id: i32, position: DVec3, look: Look, flags: RelativeFlags) -> Vec<u8> {
    let mut body = var(clientbound_v778::play_clientbound::PLAYER_POSITION);
    ClientboundPlayerPosition {
        teleport_id: VarInt(id),
        position,
        velocity: DVec3::ZERO,
        look,
        flags,
    }
    .encode(&mut body)
    .unwrap();
    body
}

#[test]
fn a_teleport_is_confirmed_at_the_destination_that_the_server_sent() {
    use serverbound_v774::play_serverbound as older;
    use serverbound_v778::play_serverbound as native;
    let mut copies = Copies::joined(PROTOCOL_1_21_11, <[u8]>::to_vec);
    let answer = |position, look| encoded(&(position, look, true));
    let accepted = |id, position, look| {
        Ok(vec![(
            native::ACCEPT_TELEPORTATION,
            encoded(&(VarInt(id), position, look)),
        )])
    };
    let turned = |yaw, pitch| Look { yaw, pitch };
    let turns = RelativeFlags::ROTATION;
    let first = DVec3::new(0.5, 100.0, 0.5);
    let next = DVec3::new(8.5, 100.0, 0.5);

    copies.send(&teleport(
        5,
        first,
        turned(30.0, 5.0),
        RelativeFlags::default(),
    ));
    assert_eq!(
        copies.receive(older::ACCEPT_TELEPORTATION, &var(5)),
        accepted(5, first, turned(30.0, 5.0))
    );
    let fallen = answer(DVec3::new(0.5, 99.0, 0.5), turned(40.0, 5.0));
    assert_eq!(
        copies.receive(older::MOVE_PLAYER_POS_ROT, &fallen),
        Ok(vec![(native::MOVE_PLAYER_POS_ROT, fallen.clone())]),
        "a client that fell moved"
    );
    assert_eq!(
        copies.receive(
            older::MOVE_PLAYER_POS_ROT,
            &answer(first, turned(30.0, 5.0))
        ),
        Ok(vec![]),
        "the answer of the client"
    );

    copies.send(&teleport(6, first, turned(90.0, 0.0), turns));
    copies.send(&teleport(7, next, turned(90.0, 88.0), turns));
    for (id, answered, look, reason) in [
        (
            6,
            first,
            turned(130.0, 5.0),
            "the server ignores a replaced teleport",
        ),
        (
            7,
            next,
            turned(220.0, 90.0),
            "the client knows its rotation",
        ),
    ] {
        assert_eq!(
            copies.receive(older::ACCEPT_TELEPORTATION, &var(id)),
            Ok(vec![])
        );
        assert_eq!(
            copies.receive(older::MOVE_PLAYER_POS_ROT, &answer(answered, look)),
            accepted(id, answered, look),
            "{reason}"
        );
    }
}

fn reversed_world_clocks(record: &[u8]) -> Vec<u8> {
    let (id, body) = split(record);
    if id != clientbound_v778::configuration_clientbound::REGISTRY_DATA {
        return record.to_vec();
    }
    let mut data = registry_data(body);
    if data.registry != "minecraft:world_clock" {
        return record.to_vec();
    }
    data.entries.reverse();
    let keys: Vec<String> = data
        .entries
        .iter()
        .map(|entry| entry.id.to_string())
        .collect();
    assert_eq!(keys, ["minecraft:the_end", "minecraft:overworld"]);
    let mut out = var(id);
    data.encode(&mut out).unwrap();
    out
}

fn clock(id: i32, total: i64, rate: f32) -> Vec<u8> {
    [
        var(id),
        var_long(total),
        0.0f32.to_be_bytes().to_vec(),
        rate.to_be_bytes().to_vec(),
    ]
    .concat()
}

fn day_time(game_time: i64, day_time: i64, advances: bool) -> Vec<u8> {
    [
        game_time.to_be_bytes().to_vec(),
        day_time.to_be_bytes().to_vec(),
        vec![u8::from(advances)],
    ]
    .concat()
}

#[test]
fn the_day_time_follows_the_overworld_clock_when_it_is_not_the_first_clock() {
    let mut copies = Copies::joined(PROTOCOL_1_21_11, reversed_world_clocks);
    let time = [
        100i64.to_be_bytes().to_vec(),
        var(2),
        clock(0, 18_000, 0.0),
        clock(1, 6_000, 1.0),
    ]
    .concat();
    assert_eq!(
        copies.send(&packet(clientbound_v778::play_clientbound::SET_TIME, &time)),
        [(
            clientbound_v774::play_clientbound::SET_TIME,
            day_time(100, 6_000, true)
        )]
    );
}

#[test]
fn a_reconfiguration_with_new_world_clocks_forgets_the_clock_state_of_the_last_level() {
    let mut copies = Copies::joined(PROTOCOL_1_21_11, <[u8]>::to_vec);
    let running = [100i64.to_be_bytes().to_vec(), var(1), clock(0, 6_000, 1.0)].concat();
    assert_eq!(
        copies.send(&packet(
            clientbound_v778::play_clientbound::SET_TIME,
            &running
        )),
        [(
            clientbound_v774::play_clientbound::SET_TIME,
            day_time(100, 6_000, true)
        )]
    );

    copies.send(&packet(
        clientbound_v778::play_clientbound::START_CONFIGURATION,
        &[],
    ));
    copies
        .receive(
            serverbound_v774::play_serverbound::CONFIGURATION_ACKNOWLEDGED,
            &[],
        )
        .unwrap();
    copies.configure(reversed_world_clocks);

    let empty = [200i64.to_be_bytes().to_vec(), var(0)].concat();
    assert_eq!(
        copies.send(&packet(
            clientbound_v778::play_clientbound::SET_TIME,
            &empty
        )),
        [(
            clientbound_v774::play_clientbound::SET_TIME,
            day_time(200, 0, false)
        )]
    );
}

#[test]
fn a_mount_screen_of_a_nautilus_hides_its_container_packets_until_it_closes() {
    const NAUTILUS: i32 = 12;
    const CONTAINER: i32 = 1;
    let mut copies = Copies::joined(PROTOCOL_1_21_9, <[u8]>::to_vec);
    copies.send(&packet(
        clientbound_v778::play_clientbound::ADD_ENTITY,
        &spawn(NAUTILUS, EntityType::Nautilus),
    ));
    let screen = [var(CONTAINER), var(3), NAUTILUS.to_be_bytes().to_vec()].concat();
    let data = [
        var(CONTAINER),
        0i16.to_be_bytes().to_vec(),
        1i16.to_be_bytes().to_vec(),
    ]
    .concat();
    let close = var(CONTAINER);
    for (id, body) in [
        (
            clientbound_v778::play_clientbound::MOUNT_SCREEN_OPEN,
            &screen,
        ),
        (
            clientbound_v778::play_clientbound::CONTAINER_SET_DATA,
            &data,
        ),
        (clientbound_v778::play_clientbound::CONTAINER_CLOSE, &close),
    ] {
        assert_eq!(copies.send(&packet(id, body)), []);
    }
    assert_eq!(
        copies.send(&packet(
            clientbound_v778::play_clientbound::CONTAINER_CLOSE,
            &close
        )),
        [(clientbound_v773::play_clientbound::CONTAINER_CLOSE, close)]
    );
}

#[test]
fn a_mannequin_reaches_a_1_21_8_client_as_a_listed_player_until_the_level_ends() {
    const MANNEQUIN: i32 = 12;
    let ids = |packets: Vec<Packet>| packets.into_iter().map(|(id, _)| id).collect::<Vec<_>>();
    let mut copies = Copies::joined(PROTOCOL_1_21_7, <[u8]>::to_vec);
    let spawned = copies.send(&packet(
        clientbound_v778::play_clientbound::ADD_ENTITY,
        &spawn(MANNEQUIN, EntityType::Mannequin),
    ));
    assert_eq!(
        ids(spawned),
        [
            clientbound_v772::play_clientbound::PLAYER_INFO_UPDATE,
            clientbound_v772::play_clientbound::SET_PLAYER_TEAM,
            clientbound_v772::play_clientbound::ADD_ENTITY,
        ]
    );
    let ended = copies.send(&packet(
        clientbound_v778::play_clientbound::START_CONFIGURATION,
        &[],
    ));
    assert_eq!(
        ids(ended),
        [
            clientbound_v772::play_clientbound::PLAYER_INFO_REMOVE,
            clientbound_v772::play_clientbound::START_CONFIGURATION,
        ]
    );
}

fn respawn(level: &str) -> Vec<u8> {
    [
        var(0),
        string(level),
        var(0),
        var(0),
        vec![0, 0],
        var(0),
        var(63),
        vec![0],
    ]
    .concat()
}

#[test]
fn only_a_respawn_to_another_level_forgets_the_entities_of_the_last_level() {
    const MANNEQUIN: i32 = 12;
    let ids = |packets: Vec<Packet>| packets.into_iter().map(|(id, _)| id).collect::<Vec<_>>();
    let mut copies = Copies::joined(PROTOCOL_1_21_7, <[u8]>::to_vec);
    copies.send(&packet(
        clientbound_v778::play_clientbound::ADD_ENTITY,
        &spawn(MANNEQUIN, EntityType::Mannequin),
    ));
    let mut travel = |level| {
        ids(copies.send(&packet(
            clientbound_v778::play_clientbound::RESPAWN,
            &respawn(level),
        )))
    };
    assert_eq!(
        [
            travel("minecraft:overworld"),
            travel("minecraft:the_nether"),
            travel("minecraft:overworld"),
        ],
        [
            vec![clientbound_v772::play_clientbound::RESPAWN],
            vec![
                clientbound_v772::play_clientbound::PLAYER_INFO_REMOVE,
                clientbound_v772::play_clientbound::RESPAWN,
            ],
            vec![clientbound_v772::play_clientbound::RESPAWN],
        ]
    );
}

struct Block {
    subjects: Subjects,
    packets: Vec<Vec<u8>>,
}

impl Block {
    fn new(subjects: Subjects, packets: Vec<Vec<u8>>) -> Self {
        Self { subjects, packets }
    }

    fn records(&self) -> BytesMut {
        let mut records = BytesMut::new();
        for packet in &self.packets {
            put_raw(&mut records, packet).unwrap();
        }
        records
    }
}

fn appearance(entity: i32, kind: EntityType) -> Vec<Vec<u8>> {
    use clientbound_v778::play_clientbound as id;
    let health = [vec![9, 3], 7.0f32.to_be_bytes().to_vec()].concat();
    let data = [var(entity), vec![0, 0, 2], health, vec![0xFF]].concat();
    let mut attributes = [var(entity), var(2)].concat();
    for key in ["movement_speed", "waypoint_transmit_range"] {
        attributes.extend(var(registry_id(
            778,
            "minecraft:attribute",
            &format!("minecraft:{key}"),
        )));
        attributes.extend(0.25f64.to_be_bytes());
        attributes.extend(var(0));
    }
    vec![
        packet(id::BUNDLE_DELIMITER, &[]),
        packet(id::ADD_ENTITY, &spawn(entity, kind)),
        packet(id::SET_ENTITY_DATA, &data),
        packet(id::UPDATE_ATTRIBUTES, &attributes),
        packet(id::BUNDLE_DELIMITER, &[]),
    ]
}

fn activity(entity: i32) -> Vec<Vec<u8>> {
    use clientbound_v778::play_clientbound as id;
    let entity_id = VarInt(entity);
    let delta = VecDelta::Linear([312, -87, 1204]);
    let (x_rot, y_rot) = (ByteAngle(9), ByteAngle(40));
    let on_ground = true;
    let head = ClientboundRotateHead {
        entity_id,
        y_head_rot: y_rot,
    };
    let step = ClientboundMoveEntityPos {
        entity_id,
        delta: delta.clone(),
        on_ground,
    };
    let turned_step = ClientboundMoveEntityPosRot {
        entity_id,
        delta,
        y_rot,
        x_rot,
        on_ground,
    };
    let turn = ClientboundMoveEntityRot {
        entity_id,
        on_ground,
        y_rot,
        x_rot,
    };
    let sync = ClientboundEntityPositionSync {
        entity_id,
        position: PositionPath::Linear(DVec3::new(1.5, 64.0, -3.25)),
        look: Look::default(),
        head_yaw: 30.0,
        on_ground,
    };
    let motion = ClientboundSetEntityMotion {
        entity_id,
        velocity: LpVec3(DVec3::new(0.1, 0.4, 0.0)),
    };
    let flags = [var(entity), vec![0, 0, 8, 0xFF]].concat();
    vec![
        packet(id::ROTATE_HEAD, &encoded(&head)),
        packet(id::MOVE_ENTITY_POS, &encoded(&step)),
        packet(id::MOVE_ENTITY_POS_ROT, &encoded(&turned_step)),
        packet(id::MOVE_ENTITY_ROT, &encoded(&turn)),
        packet(id::ENTITY_POSITION_SYNC, &encoded(&sync)),
        packet(id::SET_ENTITY_MOTION, &encoded(&motion)),
        packet(
            id::ENTITY_EVENT,
            &[&entity.to_be_bytes()[..], &[3]].concat(),
        ),
        packet(id::SET_ENTITY_DATA, &flags),
    ]
}

fn players_among_mannequins() -> Vec<Block> {
    use clientbound_v778::play_clientbound as id;
    const MANNEQUIN: i32 = 12;
    const PLAYERS: [i32; 2] = [13, 15];
    let removal = |entity| vec![packet(id::REMOVE_ENTITIES, &[var(1), var(entity)].concat())];
    let travel = |level| Block::new(Subjects::Any, vec![packet(id::RESPAWN, &respawn(level))]);
    let mut blocks = Vec::new();
    for level in ["minecraft:overworld", "minecraft:the_nether"] {
        blocks.push(travel(level));
        for kind in [
            EntityType::Mannequin,
            EntityType::Zombie,
            EntityType::Mannequin,
        ] {
            let [first, second] = PLAYERS;
            blocks.extend([
                Block::new(Subjects::Players, appearance(first, EntityType::Player)),
                Block::new(Subjects::Introduced, appearance(MANNEQUIN, kind)),
                Block::new(Subjects::Players, appearance(second, EntityType::Player)),
                Block::new(Subjects::Players, activity(first)),
                Block::new(Subjects::Any, activity(MANNEQUIN)),
                Block::new(Subjects::Players, activity(second)),
                Block::new(Subjects::Players, removal(first)),
                Block::new(Subjects::Any, removal(MANNEQUIN)),
                Block::new(Subjects::Players, removal(second)),
            ]);
        }
        blocks.push(Block::new(
            Subjects::Introduced,
            appearance(MANNEQUIN, EntityType::Mannequin),
        ));
    }
    blocks
}

#[test]
fn players_among_mannequins_reach_a_client_unchanged_through_the_shared_form() {
    let blocks = players_among_mannequins();
    for protocol in [769, 770, 771, 772, 773, 774, 775, 777] {
        let mut shared = Copies::joined(protocol, <[u8]>::to_vec);
        let mut alone = Copies::joined(protocol, <[u8]>::to_vec);
        for (at, block) in blocks.iter().enumerate() {
            let records = block.records();
            assert!(
                block.subjects == Subjects::Any
                    || shared.queue.shares_records(&records, block.subjects),
                "{protocol} {at}"
            );
            if block.packets.len() == appearance(0, EntityType::Player).len() {
                assert_eq!(Transform::subjects(&records), block.subjects, "{at}");
            }
            for packet in &block.packets {
                assert_eq!(
                    shared.send_about(packet, block.subjects),
                    alone.send(packet),
                    "{protocol} {at} {}",
                    split(packet).0
                );
            }
        }
        assert_eq!(shared.counters(), alone.counters(), "{protocol}");
    }
}

fn encoded(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn plain(value: &str) -> RawText<'static> {
    raw_text(&Text::<ItemHover>::plain(value.to_owned()))
}

fn hovered(entity: &str) -> RawText<'static> {
    let mut text = Text::<ItemHover>::plain("x");
    text.style.hover_event = Some(HoverEvent::ShowEntity {
        id: entity.parse().unwrap(),
        uuid: Uuid::from_u128(0x00000001_00000002_00000003_00000004),
        name: None,
    });
    raw_text(&text)
}

fn raw_text(text: &Text) -> RawText<'static> {
    let bytes = encoded(text);
    RawText::decode(&mut bytes.as_slice()).unwrap().into_owned()
}

fn sound(protocol: i32, key: &str) -> i32 {
    registry_id(protocol, "minecraft:sound_event", key)
}

fn holder(key: &str) -> Sound<mcrs_minecraft_registries::Wire> {
    Sound::<mcrs_minecraft_registries::Wire>::Id(WireId::new(
        u16::try_from(sound(778, key)).unwrap(),
    ))
}

fn map_item_data(kind: MapDecorationType) -> Vec<u8> {
    encoded(&ClientboundMapItemData {
        map_id: VarInt(5),
        scale: 2,
        locked: true,
        decorations: Some(vec![MapDecoration {
            kind,
            x: -3,
            y: 4,
            rotation: 5,
            name: Some(plain("Base")),
        }]),
        region: Some(
            MapRegion::new(
                MapArea {
                    column: 1,
                    row: 2,
                    width: 2,
                    height: 1,
                },
                vec![6, 7],
            )
            .unwrap(),
        ),
    })
}

fn assert_reaches_a_1_21_6_client(rows: impl IntoIterator<Item = (&'static str, Packet, Packet)>) {
    let mut copies = Copies::joined(PROTOCOL_1_21_6, <[u8]>::to_vec);
    for (name, (id, body), old) in rows {
        assert_eq!(copies.send(&packet(id, &body)), [old], "{name}");
    }
}

#[test]
fn each_title_packet_reaches_a_1_21_6_client() {
    use clientbound_v771::play_clientbound as old;
    use clientbound_v778::play_clientbound as new;

    let title = |entity| {
        encoded(&ClientboundSetTitleText {
            text: hovered(entity),
        })
    };
    let subtitle = encoded(&ClientboundSetSubtitleText { text: plain("Sub") });
    let animation = encoded(&ClientboundSetTitlesAnimation {
        fade_in: 10,
        stay: 70,
        fade_out: 20,
    });
    let clear = encoded(&ClientboundClearTitles { reset_times: true });
    assert_reaches_a_1_21_6_client([
        (
            "set_title_text",
            (new::SET_TITLE_TEXT, title("minecraft:cushion")),
            (old::SET_TITLE_TEXT, title("minecraft:interaction")),
        ),
        (
            "set_subtitle_text",
            (new::SET_SUBTITLE_TEXT, subtitle.clone()),
            (old::SET_SUBTITLE_TEXT, subtitle),
        ),
        (
            "set_titles_animation",
            (new::SET_TITLES_ANIMATION, animation.clone()),
            (old::SET_TITLES_ANIMATION, animation),
        ),
        (
            "clear_titles",
            (new::CLEAR_TITLES, clear.clone()),
            (old::CLEAR_TITLES, clear),
        ),
    ]);
}

#[test]
fn the_team_map_and_boss_bar_packets_reach_a_1_21_6_client() {
    use clientbound_v771::play_clientbound as old;
    use clientbound_v778::play_clientbound as new;

    let team = encoded(&ClientboundSetPlayerTeam {
        name: Cow::Borrowed("t"),
        action: TeamAction::Create {
            settings: TeamSettings {
                display_name: plain("Team"),
                prefix: hovered("minecraft:cushion"),
                suffix: plain("S"),
                name_tag_visibility: NameTagVisibility::HideForOtherTeams,
                collision_rule: CollisionRule::PushOwnTeam,
                color: Some(NamedColor::DarkPurple),
                options: TeamOptions::new().with_friendly_fire(false),
            },
            members: vec![Cow::Borrowed("alpha")],
        },
    });
    let team_771 = [
        string("t"),
        vec![0],
        encoded(&plain("Team")),
        vec![0x02],
        var(2),
        var(3),
        var(5),
        encoded(&hovered("minecraft:interaction")),
        encoded(&plain("S")),
        var(1),
        string("alpha"),
    ]
    .concat();
    let boss = encoded(&ClientboundBossEvent {
        id: Uuid::from_u128(0x11111111_1111_4111_8111_111111111111),
        operation: BossBarOperation::Add {
            name: plain("Bar"),
            progress: 0.5,
            look: BossBarLook {
                color: BossBarColor::Yellow,
                style: BossBarStyle::Notched20,
            },
            flags: BossBarFlags::new().with_dense_fog(true),
        },
    });
    assert_reaches_a_1_21_6_client([
        (
            "set_player_team",
            (new::SET_PLAYER_TEAM, team),
            (old::SET_PLAYER_TEAM, team_771),
        ),
        (
            "map_item_data",
            (
                new::MAP_ITEM_DATA,
                map_item_data(MapDecorationType::AncientCity),
            ),
            (
                old::MAP_ITEM_DATA,
                map_item_data(MapDecorationType::RedMarker),
            ),
        ),
        (
            "boss_event",
            (new::BOSS_EVENT, boss.clone()),
            (old::BOSS_EVENT, boss),
        ),
    ]);
}

#[test]
fn each_sound_packet_reaches_a_1_21_6_client() {
    use clientbound_v771::play_clientbound as old;
    use clientbound_v778::play_clientbound as new;

    let pig = "minecraft:entity.pig.ambient";
    let horn = "minecraft:item.goat_horn.sound.0";
    for key in [pig, horn] {
        assert_ne!(sound(778, key), sound(771, key), "{key}");
    }
    let position = SoundPosition::from(DVec3::new(0.5, -60.0, 0.5));
    let positional = encoded(&ClientboundSound {
        sound: holder(pig),
        category: SoundCategory::Ui,
        position,
        volume: 1.0,
        pitch: 0.5,
        seed: 42,
    });
    let positional_771 = [
        var(sound(771, pig) + 1),
        var(10),
        encoded(&position),
        1.0f32.to_be_bytes().to_vec(),
        0.5f32.to_be_bytes().to_vec(),
        42i64.to_be_bytes().to_vec(),
    ]
    .concat();
    let on_entity = encoded(&ClientboundSoundEntity {
        sound: holder(horn),
        category: SoundCategory::Record,
        entity_id: VarInt(9),
        volume: 4.0,
        pitch: 1.0,
        seed: -7,
    });
    let on_entity_771 = [
        var(sound(771, horn) + 1),
        var(2),
        var(9),
        4.0f32.to_be_bytes().to_vec(),
        1.0f32.to_be_bytes().to_vec(),
        (-7i64).to_be_bytes().to_vec(),
    ]
    .concat();
    let stop = encoded(&ClientboundStopSound {
        category: Some(SoundCategory::Ui),
        sound: Some(rl!("minecraft:entity.pig.ambient").into()),
    });

    assert_reaches_a_1_21_6_client([
        (
            "sound",
            (new::SOUND, positional),
            (old::SOUND, positional_771),
        ),
        (
            "sound_entity",
            (new::SOUND_ENTITY, on_entity),
            (old::SOUND_ENTITY, on_entity_771),
        ),
        (
            "stop_sound",
            (new::STOP_SOUND, stop.clone()),
            (old::STOP_SOUND, stop),
        ),
    ]);
}

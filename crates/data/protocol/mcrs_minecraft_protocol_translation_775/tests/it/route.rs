use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::configuration::{ClientboundUpdateTags, RegistryTags, TagGroup};
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{Hop, Session, down, session_down};
use mcrs_minecraft_protocol_translation_core::{Phase, Settings};
use mcrs_minecraft_resource::ResourceLocation;

use crate::capture::{Record, capture, split};
use crate::play::{id, var_int};

fn login_finished(protocol: i32) -> Vec<u8> {
    capture(protocol)
        .into_iter()
        .find(|record| {
            record.phase == Phase::Login
                && record.id == clientbound_v775::login_clientbound::LOGIN_FINISHED
        })
        .map(|Record { body, .. }| body)
        .unwrap()
}

fn records(records: &[u8]) -> Vec<(i32, Vec<u8>)> {
    let mut rest = records;
    let mut packets = Vec::new();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let length = usize::try_from(u32::from_be_bytes(*length)).unwrap();
        let (packet, tail) = tail.split_at_checked(length).unwrap();
        packets.push(split(packet));
        rest = tail;
    }
    packets
}

#[test]
fn the_route_of_775_cuts_the_session_id_and_then_translates_the_configuration() {
    let route = Hop::V775.route();
    let mut buffers = TranslationBuffers::default();
    let mut session = Hop::V775.session(Settings::default()).unwrap();

    let mut packet = Vec::new();
    VarInt(clientbound_v778::login_clientbound::LOGIN_FINISHED)
        .encode(&mut packet)
        .unwrap();
    packet.extend(login_finished(776));
    let mut out = BytesMut::new();
    assert_eq!(
        down(route, &mut session, &packet, &mut out, &mut buffers).unwrap(),
        Translated::Written
    );
    assert_eq!(
        records(&out),
        [(
            clientbound_v775::login_clientbound::LOGIN_FINISHED,
            login_finished(775)
        )]
    );
    assert_eq!(session.shared.phase, Phase::Configuration);

    let tags = ClientboundUpdateTags {
        registries: vec![RegistryTags {
            registry: ResourceLocation::new_static("minecraft:block").unwrap(),
            tags: vec![TagGroup {
                name: ResourceLocation::new_static("minecraft:concrete_powders").unwrap(),
                entries: Vec::new(),
            }],
        }],
    };
    let mut packet = Vec::new();
    VarInt(clientbound_v778::configuration_clientbound::UPDATE_TAGS)
        .encode(&mut packet)
        .unwrap();
    tags.encode(&mut packet).unwrap();
    let mut out = BytesMut::new();
    down(route, &mut session, &packet, &mut out, &mut buffers).unwrap();
    let [(id, body)] = &records(&out)[..] else {
        panic!("one update_tags record");
    };
    assert_eq!(
        *id,
        clientbound_v775::configuration_clientbound::UPDATE_TAGS
    );
    let translated = ClientboundUpdateTags::decode(&mut body.as_slice()).unwrap();
    let names: Vec<String> = translated.registries[0]
        .tags
        .iter()
        .map(|group| group.name.to_string())
        .collect();
    assert_eq!(
        names,
        ["minecraft:concrete_powders", "minecraft:concrete_powder"]
    );
}

fn deliver(session: &mut Session, id: i32, body: &[u8]) -> Vec<(i32, Vec<u8>)> {
    let route = Hop::V775.route();
    let mut buffers = TranslationBuffers::default();
    let packet = [var_int(id), body.to_vec()].concat();
    let mut out = BytesMut::new();
    if down(route, session, &packet, &mut out, &mut buffers).unwrap() == Translated::Unchanged {
        return vec![(id, body.to_vec())];
    }
    let mut delivered = Vec::new();
    for (marked, body) in records(&out) {
        let packet = [var_int(marked), body].concat();
        let mut out = BytesMut::new();
        session_down(route, session, &packet, &mut out, &mut buffers).unwrap();
        delivered.extend(records(&out));
    }
    delivered
}

fn spawned() -> Session {
    let mut session = Hop::V775.session(Settings::default()).unwrap();
    session.shared.phase = Phase::Game;
    let spawn = |entity: i32, key: &str| {
        let kind = id(778, "minecraft:entity_type", key);
        [
            var_int(entity),
            vec![0; 16],
            var_int(kind),
            vec![0; 28],
            var_int(0),
        ]
        .concat()
    };
    for (entity, key) in [
        (1, "minecraft:sulfur_cube"),
        (2, "minecraft:tnt_minecart"),
        (3, "minecraft:pig"),
    ] {
        deliver(
            &mut session,
            clientbound_v778::play_clientbound::ADD_ENTITY,
            &spawn(entity, key),
        );
    }
    session
}

fn check(session: &mut Session, cases: Vec<(&str, i32, Vec<u8>, Vec<(i32, Vec<u8>)>, u64)>) {
    for (name, source, body, expected, dropped) in cases {
        let before = session.shared.counters.dropped;
        assert_eq!(deliver(session, source, &body), expected, "{name}");
        assert_eq!(session.shared.counters.dropped - before, dropped, "{name}");
    }
}

#[test]
fn the_cube_mobs_and_the_tnt_minecart_take_the_26_1_entity_data_and_events() {
    let mut session = spawned();
    let boolean = |index: u8| vec![index, 8, 1];
    let int = |index: u8, value: i32| [vec![index, 1], var_int(value)].concat();
    let event = |entity: i32, event: u8| [entity.to_be_bytes().to_vec(), vec![event]].concat();
    let data =
        |entity: i32, values: &[Vec<u8>]| [var_int(entity), values.concat(), vec![0xFF]].concat();
    check(
        &mut session,
        vec![
            (
                "a sulfur cube keeps its size at index 16 and loses the other indices",
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                data(
                    1,
                    &[
                        boolean(16),
                        boolean(17),
                        int(18, 2),
                        int(19, 30),
                        boolean(20),
                        int(1, 7),
                    ],
                ),
                vec![(
                    clientbound_v775::play_clientbound::SET_ENTITY_DATA,
                    data(1, &[int(16, 2), int(1, 7)]),
                )],
                0,
            ),
            (
                "entity data with no index that stays is dropped",
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                data(1, &[boolean(16)]),
                Vec::new(),
                1,
            ),
            (
                "entity data of an id with no kept type and each index below 16 stays",
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                data(9, &[int(1, 7), boolean(15)]),
                vec![(
                    clientbound_v775::play_clientbound::SET_ENTITY_DATA,
                    data(9, &[int(1, 7), boolean(15)]),
                )],
                0,
            ),
            (
                "entity data of an id with no kept type and an index of 16 is dropped",
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                data(9, &[int(1, 7), boolean(16)]),
                Vec::new(),
                1,
            ),
            (
                "the fuse event of a tnt minecart becomes 10",
                clientbound_v778::play_clientbound::ENTITY_EVENT,
                event(2, 70),
                vec![(
                    clientbound_v775::play_clientbound::ENTITY_EVENT,
                    event(2, 10),
                )],
                0,
            ),
            (
                "the event 70 of another type stays",
                clientbound_v778::play_clientbound::ENTITY_EVENT,
                event(3, 70),
                vec![(
                    clientbound_v775::play_clientbound::ENTITY_EVENT,
                    event(3, 70),
                )],
                0,
            ),
            (
                "the event 70 of an id with no kept type is dropped",
                clientbound_v778::play_clientbound::ENTITY_EVENT,
                event(9, 70),
                Vec::new(),
                1,
            ),
            (
                "another event of an id with no kept type stays",
                clientbound_v778::play_clientbound::ENTITY_EVENT,
                event(9, 3),
                vec![(
                    clientbound_v775::play_clientbound::ENTITY_EVENT,
                    event(9, 3),
                )],
                0,
            ),
        ],
    );
}

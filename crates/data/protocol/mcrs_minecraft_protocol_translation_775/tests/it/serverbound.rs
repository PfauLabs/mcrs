use crate::components::{newer_id, older_id};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::{ITEM_775, ITEM_776, Item};
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_layout::layouts;
use std::collections::BTreeMap;

use crate::driver::up;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Encode, VarInt};
use mcrs_minecraft_protocol_layout::Walker;
use mcrs_minecraft_protocol_serverbound::packet_ids::v775 as serverbound_v775;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Malformed, Phase, Records, Schema, SessionState, Settings, TranslateError,
};

use crate::capture::split;
use crate::stack::{item, lengthed, stack_of, typed_nbt, unlengthed};
use mcrs_minecraft_item_shape::SHAPES_775;

const ACCEPT_TELEPORTATION: &str = "minecraft:accept_teleportation";
const MAGIC: &[u8] = b"MCRSCAP\x01";
const SERVERBOUND: u8 = 0;
const PLAY: u8 = 4;
const HEADER: usize = 18;

type Packet = (i32, Vec<u8>);

struct Inbound {
    hop: HopContext,
    state: SessionState,
}

impl Inbound {
    fn new() -> Self {
        let schema = |protocol| Schema::of(protocol).unwrap();
        Self {
            hop: HopContext::new(schema(776), schema(775)).unwrap(),
            state: SessionState::new(Settings::default(), schema(776), schema(775)).unwrap(),
        }
    }

    fn send(&mut self, id: i32, body: &[u8]) -> Result<Vec<Packet>, TranslateError> {
        self.send_in(Phase::Game, id, body)
    }

    fn send_in(
        &mut self,
        phase: Phase,
        id: i32,
        body: &[u8],
    ) -> Result<Vec<Packet>, TranslateError> {
        let creative = phase == Phase::Game
            && id == serverbound_v775::play_serverbound::SET_CREATIVE_MODE_SLOT;
        let sent = if creative {
            lengthed(&SHAPES_775, body)
        } else {
            body.to_vec()
        };
        let body = sent.as_slice();
        let mut buf = Vec::new();
        let translated = up(
            &self.hop,
            &mut self.state,
            phase,
            Frame { id, body },
            &mut Records {
                buf: &mut buf,
                edits: &mut Edits::default(),
            },
        )?;
        if translated == Translated::Unchanged {
            let renumbered = self.hop.plans.up(phase).unwrap().renumber(id)?;
            return Ok(vec![(
                renumbered,
                if creative {
                    unlengthed(body)
                } else {
                    body.to_vec()
                },
            )]);
        }
        let mut rest = buf.as_slice();
        let mut packets = Vec::new();
        while let Some((length, tail)) = rest.split_first_chunk::<4>() {
            let (packet, tail) = tail
                .split_at_checked(usize::try_from(u32::from_be_bytes(*length)).unwrap())
                .unwrap();
            rest = tail;
            packets.push(split(packet));
        }
        if creative {
            for (_, body) in &mut packets {
                *body = unlengthed(body);
            }
        }
        Ok(packets)
    }
}

fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

fn string(text: &str) -> Vec<u8> {
    [
        var_int(i32::try_from(text.len()).unwrap()),
        text.as_bytes().to_vec(),
    ]
    .concat()
}

fn names(protocol: i32) -> Vec<String> {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/packets.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let tables: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    tables["play/serverbound"].clone()
}

fn be(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |value, byte| value << 8 | usize::from(*byte))
}

#[test]
fn every_serverbound_record_of_the_capture_goes_up_and_decodes_by_the_26_2_table() {
    let bytes = std::fs::read(std::path::Path::new("tests/fixtures/775.serverbound.cap")).unwrap();
    let (older, newer) = (names(775), names(776));
    let mut inbound = Inbound::new();
    let mut walker = Walker::new(layouts_776().stacks, |_| {});
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let (mut seen, mut rewritten) = (0, 0);
    while !rest.is_empty() {
        let (head, tail) = rest.split_at_checked(HEADER).unwrap();
        let (packet, tail) = tail.split_at_checked(be(&head[14..18])).unwrap();
        rest = tail;
        assert_eq!((head[8], head[9]), (SERVERBOUND, PLAY));
        let (id, body) = split(packet);
        let out = inbound.send(id, &body).unwrap();
        seen += 1;
        let name = &older[usize::try_from(id).unwrap()];
        for (target, translated) in &out {
            let layout =
                layouts_776().packet(ConnectionState::Game, PacketSide::Serverbound, *target);
            let target = &newer[usize::try_from(*target).unwrap()];
            if name == "minecraft:spectate_entity" {
                assert_eq!(target, "minecraft:spectator_action");
            } else {
                assert_eq!(target, name);
            }
            match layout.filter(|_| target != ACCEPT_TELEPORTATION) {
                Some(layout) => walker.body(&layout.layout, translated).unwrap(),
                None if target == name => assert_eq!(translated, &body, "{name}"),
                None => {}
            }
            rewritten += usize::from(translated != &body);
        }
    }
    assert_eq!(seen, 307);
    assert_eq!(
        rewritten, 3,
        "the spectator attack and the two container clicks"
    );
    assert_eq!(inbound.state.counters.dropped, 0);
}

#[test]
fn a_spectator_attack_becomes_the_entity_id_plus_one() {
    let cases = [
        (0, Some(1)),
        (1, Some(2)),
        (300, Some(301)),
        (i32::MAX - 1, Some(i32::MAX)),
        (i32::MAX, None),
        (-1, None),
    ];
    for (entity, action) in cases {
        let mut inbound = Inbound::new();
        let got = inbound
            .send(
                serverbound_v775::play_serverbound::SPECTATE_ENTITY,
                &var_int(entity),
            )
            .unwrap();
        let expected: Vec<Packet> = action
            .map(|action| {
                (
                    serverbound_v776::play_serverbound::SPECTATOR_ACTION,
                    var_int(action),
                )
            })
            .into_iter()
            .collect();
        assert_eq!(got, expected, "{entity}");
        assert_eq!(inbound.state.counters.dropped, u64::from(action.is_none()));
    }
}

#[test]
fn a_debug_subscription_request_keeps_each_id_once_in_the_order_of_its_first_place() {
    let request = |ids: &[i32]| {
        let mut body = var_int(i32::try_from(ids.len()).unwrap());
        ids.iter().for_each(|id| body.extend(var_int(*id)));
        body
    };
    let twice: Vec<i32> = (0..16).chain(0..16).collect();
    let cases: [(&[i32], &[i32]); 5] = [
        (&[], &[]),
        (&[3, 1, 3, 2, 1, 3], &[3, 1, 2]),
        (&[5, 6, 7], &[5, 6, 7]),
        (&[0; 40], &[0]),
        (&twice, &twice[..16]),
    ];
    for (ids, expected) in cases {
        let mut inbound = Inbound::new();
        let got = inbound
            .send(
                serverbound_v775::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
                &request(ids),
            )
            .unwrap();
        assert_eq!(
            got,
            vec![(
                serverbound_v776::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
                request(expected)
            )]
        );
    }
    for outside in [16, -1] {
        let mut inbound = Inbound::new();
        assert_eq!(
            inbound.send(
                serverbound_v775::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
                &request(&[0, outside])
            ),
            Err(TranslateError::Malformed(Malformed::Body)),
            "{outside}"
        );
    }
}

#[test]
fn an_answer_of_known_packs_goes_up_as_an_empty_list() {
    let pack = [string("minecraft"), string("core"), string("26.1.2")].concat();
    let answer =
        |count: usize| [var_int(i32::try_from(count).unwrap()), pack.repeat(count)].concat();
    for count in [0, 1, 64] {
        let mut inbound = Inbound::new();
        assert_eq!(
            inbound
                .send_in(
                    Phase::Configuration,
                    serverbound_v775::configuration_serverbound::SELECT_KNOWN_PACKS,
                    &answer(count)
                )
                .unwrap(),
            vec![(
                serverbound_v776::configuration_serverbound::SELECT_KNOWN_PACKS,
                var_int(0)
            )],
            "{count}"
        );
        let counters = inbound.state.counters;
        assert_eq!(
            (counters.dropped, counters.pruned),
            (0, u64::try_from(count).unwrap())
        );
    }
    let mut inbound = Inbound::new();
    assert_eq!(
        inbound.send_in(
            Phase::Configuration,
            serverbound_v775::configuration_serverbound::SELECT_KNOWN_PACKS,
            &answer(65)
        ),
        Err(TranslateError::Malformed(Malformed::Body))
    );
}

#[test]
fn a_bed_block_entity_of_a_creative_stack_is_pruned_going_up() {
    let apple = |protocol| item(protocol, "minecraft:apple");
    let bed = typed_nbt(775, "minecraft:bed", vec![]);
    let slot = vec![0, 36];
    let mut inbound = Inbound::new();
    assert_eq!(
        inbound.send(
            serverbound_v775::play_serverbound::SET_CREATIVE_MODE_SLOT,
            &[
                slot.clone(),
                stack_of(
                    apple(775),
                    &[(older_id(DataComponentType::BlockEntityData), bed)],
                    &[]
                )
            ]
            .concat()
        ),
        Ok(vec![(
            serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT,
            [slot, stack_of(apple(776), &[], &[])].concat()
        )])
    );
    let counters = inbound.state.counters;
    assert_eq!(
        (counters.dropped, counters.degraded, counters.pruned),
        (0, 0, 1)
    );
}

#[test]
fn a_claim_of_a_container_click_maps_its_item_and_component_ids_and_keeps_hash_and_count() {
    let click = |item: u32, component: u16| {
        let claim = [
            vec![1],
            var_int(i32::try_from(item).unwrap()),
            var_int(7),
            var_int(1),
            var_int(i32::from(component)),
            vec![0xde, 0xad, 0xbe, 0xef],
            var_int(1),
            var_int(i32::from(component)),
        ]
        .concat();
        [
            var_int(0),
            var_int(9),
            vec![0, 36, 0],
            var_int(0),
            var_int(1),
            vec![0, 37],
            claim.clone(),
            claim,
        ]
        .concat()
    };
    let older = older_id(DataComponentType::Lock);
    let newer = newer_id(DataComponentType::Lock);
    assert_ne!(older, newer);
    let mut inbound = Inbound::new();
    let got = inbound
        .send(
            serverbound_v775::play_serverbound::CONTAINER_CLICK,
            &click(ITEM_775.id(Item::Brick).unwrap(), older),
        )
        .unwrap();
    assert_eq!(
        got,
        vec![(
            serverbound_v776::play_serverbound::CONTAINER_CLICK,
            click(ITEM_776.id(Item::Brick).unwrap(), newer)
        )]
    );
}

fn layouts_776() -> &'static Layouts {
    layouts(776).unwrap()
}

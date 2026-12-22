use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_layout::layouts;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use mcrs_minecraft_protocol_layout::LayoutError;
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_layout::Walker;
use mcrs_minecraft_protocol_translation_core::Schema;

use crate::wire_names;

const OLDEST_CAPTURE: i32 = 772;
const MAGIC: &[u8] = b"MCRSCAP\x01";

#[derive(Default)]
struct Decoded {
    frames: BTreeMap<String, usize>,
    undescribed: BTreeSet<String>,
    failures: BTreeMap<String, (usize, LayoutError)>,
}

fn capture(protocol: i32) -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/{protocol}.cap",
        std::path::Path::new(".").display()
    );
    std::fs::read(path).unwrap()
}

fn be(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0, |value, byte| value << 8 | u32::from(*byte))
}

fn var_int(input: &mut &[u8]) -> u32 {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let (byte, rest) = input.split_first().unwrap();
        *input = rest;
        value |= u32::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    value
}

fn decode(bytes: &[u8], protocol: i32, layouts: &Layouts) -> Decoded {
    let schema = Schema::of(protocol).unwrap();
    let names = wire_names::of(schema, "packets.json");
    let mut decoded = Decoded::default();
    let mut walker = Walker::new(layouts.stacks, |_| {});
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    while !rest.is_empty() {
        let (head, tail) = rest.split_at_checked(18).unwrap();
        let length = usize::try_from(be(&head[14..18])).unwrap();
        let (mut packet, tail) = tail.split_at_checked(length).unwrap();
        rest = tail;
        assert_eq!(be(&head[10..14]), u32::try_from(protocol).unwrap());
        let (side, side_kind) = if head[8] == 0 {
            ("serverbound", PacketSide::Serverbound)
        } else {
            ("clientbound", PacketSide::Clientbound)
        };
        let (state, state_kind) = [
            ("handshake", ConnectionState::Handshaking),
            ("status", ConnectionState::Status),
            ("login", ConnectionState::Login),
            ("configuration", ConnectionState::Configuration),
            ("play", ConnectionState::Game),
        ][usize::from(head[9])];
        let table = format!("{state}/{side}");
        let id = i32::try_from(var_int(&mut packet)).unwrap();
        let name = names[&table][usize::try_from(id).unwrap()].trim_start_matches("minecraft:");
        let key = format!("{table} {name}");
        *decoded.frames.entry(key.clone()).or_default() += 1;
        let result = layouts
            .packet(state_kind, side_kind, id)
            .ok_or(LayoutError::Undescribed("the packet"))
            .and_then(|described| walker.body(&described.layout, packet));
        match result {
            Ok(()) => {}
            Err(LayoutError::Undescribed(_)) => {
                decoded.undescribed.insert(key);
            }
            Err(error) => {
                decoded.failures.entry(key).or_insert((0, error)).0 += 1;
            }
        }
    }
    decoded
}

fn undescribed(extra: &[&str]) -> BTreeSet<String> {
    [
        "configuration/clientbound update_enabled_features",
        "play/clientbound initialize_border",
    ]
    .iter()
    .chain(extra)
    .map(|key| String::from(*key))
    .collect()
}

#[test]
fn every_frame_of_a_session_walks_to_its_end_with_the_layouts_of_its_version() {
    for (protocol, layouts, extra) in [
        (
            OLDEST_CAPTURE,
            layouts_772(),
            &["play/clientbound server_data"][..],
        ),
        (Schema::native().protocol(), layouts_778(), &[][..]),
    ] {
        let decoded = decode(&capture(protocol), protocol, layouts);
        assert!(
            decoded.frames.values().sum::<usize>() > 0,
            "the fixture of {protocol} has frames"
        );
        assert_eq!(decoded.failures, BTreeMap::new(), "{protocol}");
        assert_eq!(decoded.undescribed, undescribed(extra), "{protocol}");
    }
}

#[test]
fn the_native_layouts_reject_a_session_of_the_oldest_version() {
    let decoded = decode(&capture(OLDEST_CAPTURE), OLDEST_CAPTURE, layouts_778());
    assert_ne!(decoded.failures, BTreeMap::new());
}

fn layouts_772() -> &'static Layouts {
    layouts(772).unwrap()
}

fn layouts_778() -> &'static Layouts {
    layouts(778).unwrap()
}

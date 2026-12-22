use std::borrow::Cow;
use std::fs;

use glam::DVec3;
use mcrs_minecraft_boss_bar::BossBarFlags;
use mcrs_minecraft_protocol::table::Decoded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    BossBarOperation, ClientboundBossEvent, ClientboundMapItemData, ClientboundSetPlayerTeam,
};
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_778;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::{self, ClientboundGamePacket};
use mcrs_minecraft_protocol_clientbound::{MapArea, MapRegion, MapRegionError};
use mcrs_minecraft_sound::SoundPosition;
use mcrs_minecraft_team::{
    CollisionRule, NameTagVisibility, TeamAction, TeamOptions, TeamSettings,
};
use mcrs_minecraft_text::{ItemHover, NamedColor, RawText, Text};
use serde::Deserialize;

use crate::common::{encoded, hex};

const BODIES: [&str; 6] = [
    "titles",
    "team",
    "boss-bar",
    "map",
    "map-full-region",
    "sound",
];

#[derive(Deserialize)]
struct ServerBody {
    name: String,
    packet: String,
    body: String,
}

#[derive(Deserialize)]
struct Reaction {
    name: String,
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
struct Frame {
    packet: String,
    body: Option<String>,
}

fn fixture_text(file: &str) -> String {
    let path = fs::canonicalize("../../../..")
        .unwrap()
        .join("docs/spec/fixtures/display-packets")
        .join(format!("{file}.json"));
    fs::read_to_string(path).unwrap()
}

fn packet_id(name: &str) -> i32 {
    let names = PACKET_NAMES_778
        .iter()
        .find(|names| names.state == ConnectionState::Game && names.side == PacketSide::Clientbound)
        .unwrap();
    let at = names.names.iter().position(|other| *other == name).unwrap();
    i32::try_from(at).unwrap()
}

fn read<'a>(packet: &str, body: &'a [u8]) -> Option<ClientboundGamePacket<'a>> {
    let mut reader = body;
    match game_clientbound::decode(packet_id(packet), &mut reader) {
        Ok(Decoded::Packet(decoded)) => reader.is_empty().then_some(decoded),
        Ok(other) => panic!("{packet}: the table gave {other:?}"),
        Err(_) => None,
    }
}

fn written(packet: &ClientboundGamePacket<'_>) -> Vec<u8> {
    use ClientboundGamePacket as P;
    match packet {
        P::ClientboundSetTitleText(packet) => encoded(packet),
        P::ClientboundSetSubtitleText(packet) => encoded(packet),
        P::ClientboundSetTitlesAnimation(packet) => encoded(packet),
        P::ClientboundClearTitles(packet) => encoded(packet),
        P::ClientboundSetPlayerTeam(packet) => encoded(packet),
        P::ClientboundMapItemData(packet) => encoded(packet),
        P::ClientboundBossEvent(packet) => encoded(packet),
        P::ClientboundSound(packet) => encoded(packet),
        P::ClientboundSoundEntity(packet) => encoded(packet),
        P::ClientboundStopSound(packet) => encoded(packet),
        other => panic!("not a display or sound packet: {other:?}"),
    }
}

#[test]
fn every_server_body_decodes_and_encodes_to_the_same_bytes() {
    let mut failures = Vec::new();
    let mut count = 0;
    for file in BODIES {
        let cases: Vec<ServerBody> = serde_json::from_str(&fixture_text(file)).unwrap();
        for case in cases {
            count += 1;
            let name = format!("{file}/{}", case.name);
            let body = hex(&case.body);
            match read(&case.packet, &body) {
                Some(packet) => {
                    let again = written(&packet);
                    if again != body {
                        failures.push(format!("{name}: encoded {again:02x?}"));
                    }
                }
                None => failures.push(format!("{name}: decode error")),
            }
        }
    }
    assert_eq!(count, 94);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

enum Expected {
    Refused,
    Accepted,
    Value(ClientboundGamePacket<'static>),
}

fn text(value: &str) -> RawText<'static> {
    RawText::from_text(&Text::<ItemHover>::text(value.to_owned())).unwrap()
}

fn team_update(prefix: &str, color: NamedColor) -> ClientboundGamePacket<'static> {
    ClientboundGamePacket::ClientboundSetPlayerTeam(ClientboundSetPlayerTeam {
        name: Cow::Borrowed("v"),
        action: TeamAction::Update(TeamSettings {
            display_name: text("N"),
            prefix: text(prefix),
            suffix: text(""),
            name_tag_visibility: NameTagVisibility::Always,
            collision_rule: CollisionRule::Always,
            color: Some(color),
            options: TeamOptions::new(),
        }),
    })
}

fn team_unknown(action: i8) -> ClientboundGamePacket<'static> {
    ClientboundGamePacket::ClientboundSetPlayerTeam(ClientboundSetPlayerTeam {
        name: Cow::Borrowed("v"),
        action: TeamAction::Unknown(action),
    })
}

fn map_data(region: Option<MapRegion<'static>>) -> ClientboundGamePacket<'static> {
    ClientboundGamePacket::ClientboundMapItemData(ClientboundMapItemData {
        map_id: VarInt(77),
        scale: 0,
        locked: false,
        decorations: None,
        region,
    })
}

fn bar_flags(flags: BossBarFlags) -> ClientboundGamePacket<'static> {
    ClientboundGamePacket::ClientboundBossEvent(ClientboundBossEvent {
        id: Uuid::from_u128(0x11111111_1111_4111_8111_111111111111),
        operation: BossBarOperation::UpdateFlags(flags),
    })
}

fn same(left: &ClientboundGamePacket<'_>, right: &ClientboundGamePacket<'_>) -> bool {
    use ClientboundGamePacket as P;
    match (left, right) {
        (P::ClientboundSetPlayerTeam(left), P::ClientboundSetPlayerTeam(right)) => left == right,
        (P::ClientboundMapItemData(left), P::ClientboundMapItemData(right)) => left == right,
        (P::ClientboundBossEvent(left), P::ClientboundBossEvent(right)) => left == right,
        _ => false,
    }
}

#[test]
fn the_codec_reacts_to_each_injected_body_as_the_specification_states() {
    use Expected::{Accepted, Refused, Value};

    let long_data = MapRegion::new(
        MapArea {
            column: 60,
            row: 40,
            width: 4,
            height: 30,
        },
        vec![0x12; 120],
    )
    .unwrap();
    let rows: Vec<(&str, usize, Expected)> = vec![
        ("trailing-byte", 0, Refused),
        ("map-length-high", 0, Refused),
        ("decoration-count-minus-1", 0, Refused),
        ("decoration-type-high", 0, Refused),
        ("bar-operation-6", 0, Refused),
        ("bar-colour-7", 0, Refused),
        ("bar-style-5", 0, Refused),
        ("team-unknown-action", 0, Value(team_unknown(9))),
        ("team-negative-action", 0, Value(team_unknown(-1))),
        ("team-trailing-settings", 0, Accepted),
        ("team-trailing-settings", 1, Refused),
        (
            "team-unknown-ids",
            0,
            Value(team_update("UNKNOWN ", NamedColor::Black)),
        ),
        (
            "team-negative-ids",
            0,
            Value(team_update("MINUS ", NamedColor::Black)),
        ),
        ("map-rotation-bits", 0, Accepted),
        ("map-long-data", 0, Value(map_data(Some(long_data)))),
        ("map-height-0", 0, Value(map_data(None))),
        ("map-short-data", 0, Refused),
        ("map-empty-data", 0, Refused),
        ("map-index-high", 0, Refused),
        ("map-column-wrap", 0, Refused),
        ("bar-add", 0, Accepted),
        (
            "bar-flags",
            0,
            Value(bar_flags(BossBarFlags::new().with_darken_sky(true))),
        ),
        (
            "bar-flags-high-bits",
            0,
            Value(bar_flags(BossBarFlags::new())),
        ),
        ("sound-category-10", 0, Accepted),
        ("sound-category-11", 0, Refused),
        ("sound-category-minus-1", 0, Refused),
        ("sound-entity-category-10", 0, Accepted),
        ("sound-entity-category-11", 0, Refused),
        ("sound-entity-category-minus-1", 0, Refused),
        ("stop-sound-category-10", 0, Accepted),
        ("stop-sound-category-11", 0, Refused),
        ("stop-sound-category-minus-1", 0, Refused),
    ];

    let reactions: Vec<Reaction> = serde_json::from_str(&fixture_text("client-reactions")).unwrap();
    let mut failures = Vec::new();
    for (name, frame, expected) in rows {
        let case = reactions.iter().find(|case| case.name == name).unwrap();
        let frame = &case.frames[frame];
        let body = hex(frame.body.as_ref().unwrap());
        let decoded = read(&frame.packet, &body);
        let holds = match (&expected, &decoded) {
            (Refused, None) | (Accepted, Some(_)) => true,
            (Value(value), Some(decoded)) => same(value, decoded),
            _ => false,
        };
        if !holds {
            failures.push(format!("{name}: {decoded:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_map_region_is_built_only_with_pixels_that_fill_a_rectangle_of_the_map() {
    let area = |column, row, width, height| MapArea {
        column,
        row,
        width,
        height,
    };
    let cases = [
        (area(0, 0, 0, 1), 0, Some(MapRegionError::Empty)),
        (area(0, 0, 1, 0), 0, Some(MapRegionError::Empty)),
        (area(127, 0, 2, 1), 2, Some(MapRegionError::OutsideMap)),
        (area(0, 127, 1, 2), 2, Some(MapRegionError::OutsideMap)),
        (
            area(0, 0, 2, 3),
            5,
            Some(MapRegionError::PixelCount {
                expected: 6,
                actual: 5,
            }),
        ),
        (
            area(0, 0, 2, 3),
            7,
            Some(MapRegionError::PixelCount {
                expected: 6,
                actual: 7,
            }),
        ),
        (area(0, 0, 128, 128), 16384, None),
    ];
    for (area, length, error) in cases {
        let pixels = vec![7; length];
        let region = MapRegion::new(area, pixels.clone());
        match error {
            Some(error) => assert_eq!(region, Err(error), "{area:?}"),
            None => {
                let region = region.unwrap_or_else(|e| panic!("{area:?}: {e}"));
                assert_eq!((region.area(), region.pixels()), (area, &pixels[..]));
            }
        }
    }
}

#[test]
fn a_sound_position_truncates_each_eighth_of_a_block_toward_zero() {
    let position = SoundPosition::from(DVec3::new(-1.3, -59.9, 2.6));
    let expected = [-10i32, -479, 20].map(i32::to_be_bytes).concat();
    assert_eq!(encoded(&position), expected);
}

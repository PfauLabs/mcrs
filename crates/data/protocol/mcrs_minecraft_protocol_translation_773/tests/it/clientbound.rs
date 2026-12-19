use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, counted, encoded, id, var_int};

const SOUND: &str = "minecraft:sound_event";
const MINED: i32 = 0;
const CRAFTED: i32 = 1;
const KILLED: i32 = 6;
const ENTITY: i32 = 12;
const PLAYER: i32 = 4;
const CONTAINER: i32 = 1;
const COLUMNS: i32 = 3;

fn sound(protocol: i32, key: &str) -> Vec<u8> {
    var_int(id(protocol, SOUND, key) + 1)
}

fn stats(protocol: i32) -> Vec<u8> {
    [
        var_int(3),
        var_int(MINED),
        var_int(id(protocol, "minecraft:block", "minecraft:torchflower")),
        var_int(4),
        var_int(CRAFTED),
        var_int(id(protocol, "minecraft:item", "minecraft:open_eyeblossom")),
        var_int(5),
        var_int(KILLED),
        var_int(id(protocol, "minecraft:entity_type", "minecraft:zombie")),
        var_int(6),
    ]
    .concat()
}

#[test]
fn ids_in_play_packets_take_the_1_21_10_form() {
    let sound_tail = vec![7; 29];
    let cases: [(&str, i32, Vec<u8>, i32, Vec<u8>); 3] = [
        (
            "a sound renumbers",
            source::SOUND,
            [
                sound(774, "minecraft:entity.cat.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
            target::SOUND,
            [
                sound(773, "minecraft:entity.cat.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
        ),
        (
            "a source-only sound of an entity takes its substitute",
            source::SOUND_ENTITY,
            [
                sound(774, "minecraft:entity.camel_husk.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
            target::SOUND_ENTITY,
            [sound(773, "minecraft:entity.camel.ambient"), sound_tail].concat(),
        ),
        (
            "statistics map their blocks, items and entity types",
            source::AWARD_STATS,
            stats(774),
            target::AWARD_STATS,
            stats(773),
        ),
    ];
    for (name, source_id, body, target_id, expected) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{name}");
        assert_eq!(session.counters(), counted(0, 0), "{name}");
    }
}

#[test]
fn the_world_border_takes_milliseconds_and_seconds() {
    let lerp = |time: i64| [vec![2; 16], encoded(&VarLong(time))].concat();
    let border = |lerp: i64, warning: i32| {
        [
            vec![1; 32],
            encoded(&VarLong(lerp)),
            var_int(29_999_984),
            var_int(5),
            var_int(warning),
        ]
        .concat()
    };
    let cases: [(&str, i32, Vec<u8>, i32, Vec<u8>, u64); 5] = [
        (
            "a lerp time in ticks becomes milliseconds",
            source::SET_BORDER_LERP_SIZE,
            lerp(40),
            target::SET_BORDER_LERP_SIZE,
            lerp(2000),
            0,
        ),
        (
            "a warning time of whole seconds keeps its meaning",
            source::SET_BORDER_WARNING_DELAY,
            var_int(300),
            target::SET_BORDER_WARNING_DELAY,
            var_int(15),
            0,
        ),
        (
            "a warning time of part of a second rounds to the nearest second",
            source::SET_BORDER_WARNING_DELAY,
            var_int(15),
            target::SET_BORDER_WARNING_DELAY,
            var_int(1),
            1,
        ),
        (
            "a warning time under half a second rounds to zero",
            source::SET_BORDER_WARNING_DELAY,
            var_int(9),
            target::SET_BORDER_WARNING_DELAY,
            var_int(0),
            1,
        ),
        (
            "an initialized border maps its lerp time and its warning time",
            source::INITIALIZE_BORDER,
            border(20, 25),
            target::INITIALIZE_BORDER,
            border(1000, 1),
            1,
        ),
    ];
    for (name, source_id, body, target_id, expected, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{name}");
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
}

#[test]
fn a_kinetic_hit_event_is_dropped() {
    let event = |event: u8| [ENTITY.to_be_bytes().to_vec(), vec![event]].concat();
    let cases: [(&str, u8, bool); 2] = [
        ("a kinetic hit has no 1.21.10 event", 2, false),
        ("another event goes to the client", 3, true),
    ];
    for (name, kind, kept) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source::ENTITY_EVENT, &event(kind));
        let expected: Vec<_> = kept
            .then(|| (target::ENTITY_EVENT, event(kind)))
            .into_iter()
            .collect();
        assert_eq!(got, expected, "{name}");
        assert_eq!(session.counters(), counted(u64::from(!kept), 0), "{name}");
    }
}

#[test]
fn a_mount_screen_of_a_squid_is_dropped_with_its_container_packets() {
    let open = [
        var_int(CONTAINER),
        var_int(COLUMNS),
        ENTITY.to_be_bytes().to_vec(),
    ]
    .concat();
    let data = [
        var_int(CONTAINER),
        0i16.to_be_bytes().to_vec(),
        1i16.to_be_bytes().to_vec(),
    ]
    .concat();
    let close = var_int(CONTAINER);
    let cases: [(&str, &str, bool); 3] = [
        ("a nautilus shows as a squid", "minecraft:nautilus", false),
        (
            "a zombie nautilus shows as a squid",
            "minecraft:zombie_nautilus",
            false,
        ),
        ("a horse keeps its screen", "minecraft:horse", true),
    ];
    for (name, kind, kept) in cases {
        let mut session = Session::new();
        session.state.player = Some(PLAYER);
        let native = session.native_entity(kind);
        session.state.entities.insert(ENTITY, native);
        let steps = [
            (source::MOUNT_SCREEN_OPEN, &open, target::HORSE_SCREEN_OPEN),
            (
                source::CONTAINER_SET_DATA,
                &data,
                target::CONTAINER_SET_DATA,
            ),
            (source::CONTAINER_CLOSE, &close, target::CONTAINER_CLOSE),
        ];
        for (source_id, body, target_id) in steps {
            let got = session.down(Phase::Game, source_id, body);
            let expected: Vec<_> = kept
                .then(|| (target_id, body.clone()))
                .into_iter()
                .collect();
            assert_eq!(got, expected, "{name}");
        }
        let dropped = if kept { 0 } else { 3 };
        assert_eq!(session.counters(), counted(dropped, 0), "{name}");
        let got = session.down(Phase::Game, source::CONTAINER_CLOSE, &close);
        assert_eq!(got, [(target::CONTAINER_CLOSE, close.clone())], "{name}");
    }
}

fn text(snbt: &str) -> Vec<u8> {
    encoded(&parse_tag(snbt).unwrap())
}

fn sprite(atlas: &str) -> String {
    format!(r#"{{type: "object", atlas: "{atlas}", sprite: "minecraft:item/apple"}}"#)
}

#[test]
fn a_sprite_of_the_item_atlas_takes_the_block_atlas() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "a sprite of the item atlas takes the block atlas",
            "minecraft:items",
            "minecraft:blocks",
        ),
        (
            "a sprite of the celestial atlas keeps its atlas",
            "minecraft:celestials",
            "minecraft:celestials",
        ),
        (
            "a sprite of the block atlas keeps its atlas",
            "minecraft:blocks",
            "minecraft:blocks",
        ),
    ];
    for (name, atlas, expected) in cases {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::SYSTEM_CHAT,
            &[text(&sprite(atlas)), vec![0]].concat(),
        );
        assert_eq!(
            got,
            [(
                target::SYSTEM_CHAT,
                [text(&sprite(expected)), vec![0]].concat()
            )],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, 0), "{name}");
    }
}

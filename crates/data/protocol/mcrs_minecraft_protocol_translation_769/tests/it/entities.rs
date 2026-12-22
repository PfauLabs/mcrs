use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as older;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;

use crate::run::{NEWER, OLDER, Run, encoded, id, stack, state, var};

const PLACE: [u8; 24] = [7; 24];
const ENTITY: i32 = 3;

fn add(protocol: i32, kind: &str) -> Vec<u8> {
    [
        var(ENTITY),
        vec![1; 16],
        var(id(protocol, "entity_type", kind)),
        PLACE.to_vec(),
        vec![0; 3],
        var(0),
        vec![0; 6],
    ]
    .concat()
}

fn value(index: u8, serializer: i32, value: Vec<u8>) -> Vec<u8> {
    [vec![index], var(serializer), value].concat()
}

fn data(values: &[Vec<u8>]) -> Vec<u8> {
    [var(ENTITY), values.concat(), vec![0xFF]].concat()
}

fn spawn(run: &mut Run, kind: &str) {
    run.play(newer::ADD_ENTITY, &add(NEWER, kind));
    run.track(ENTITY, kind);
}

fn orb(run: &mut Run) {
    assert_eq!(
        run.play(newer::ADD_ENTITY, &add(NEWER, "experience_orb")),
        []
    );
}

fn orb_of(value: i16) -> (i32, Vec<u8>) {
    let body = [var(ENTITY), PLACE.to_vec(), value.to_be_bytes().to_vec()].concat();
    (older::ADD_EXPERIENCE_ORB, body)
}

#[test]
fn an_orb_gets_the_value_of_its_data() {
    let mut run = Run::new();
    orb(&mut run);
    assert_eq!(
        run.play(newer::SET_ENTITY_DATA, &data(&[value(8, 1, var(37))])),
        [orb_of(37)]
    );
    assert_eq!(run.session.counters.emulated, 1);
}

#[test]
fn an_orb_without_a_value_is_released_by_the_next_packet() {
    let motion = [var(ENTITY), vec![0; 6]].concat();
    for (packet, body, target) in [
        (newer::SET_ENTITY_MOTION, motion, older::SET_ENTITY_MOTION),
        (newer::BUNDLE_DELIMITER, Vec::new(), older::BUNDLE_DELIMITER),
    ] {
        let mut run = Run::new();
        orb(&mut run);
        assert_eq!(
            run.play(packet, &body),
            [orb_of(1), (target, body.clone())],
            "{packet}"
        );
    }
}

#[test]
fn a_saddle_in_the_equipment_becomes_entity_data() {
    let equipment = |protocol| {
        [
            var(ENTITY),
            vec![7],
            stack(protocol, "saddle", &vec![], &[]),
        ]
        .concat()
    };
    let byte = |flags| data(&[value(17, 0, vec![flags])]);
    let mut run = Run::new();
    spawn(&mut run, "pig");
    assert_eq!(
        run.play(newer::SET_EQUIPMENT, &equipment(NEWER)),
        [(older::SET_ENTITY_DATA, data(&[value(17, 8, vec![1])]))]
    );

    let mut run = Run::new();
    spawn(&mut run, "horse");
    assert_eq!(
        run.play(newer::SET_ENTITY_DATA, &byte(0x02)),
        [(older::SET_ENTITY_DATA, byte(0x02))]
    );
    assert_eq!(
        run.play(newer::SET_EQUIPMENT, &equipment(NEWER)),
        [(older::SET_ENTITY_DATA, byte(0x06))]
    );
    assert_eq!(
        run.play(newer::SET_ENTITY_DATA, &byte(0x08)),
        [(older::SET_ENTITY_DATA, byte(0x0C))]
    );
}

#[test]
fn a_variant_of_a_cat_a_frog_and_a_wolf_gets_the_older_id() {
    let cat = |keys: &[&str]| keys.iter().position(|key| *key == "all_black");
    let older_cats = [
        "tabby",
        "black",
        "red",
        "siamese",
        "british_shorthair",
        "calico",
        "persian",
        "ragdoll",
        "white",
        "jellie",
        "all_black",
    ];
    let cases = [
        (
            "cat",
            19,
            22,
            0,
            22,
            i32::try_from(cat(&older_cats).unwrap()).unwrap(),
        ),
        ("frog", 17, 26, 0, 24, 2),
        ("wolf", 22, 24, 4, 23, 5),
    ];
    for (kind, index, serializer, sent, target, expected) in cases {
        let mut run = Run::new();
        register(&mut run, "cat_variant", &["all_black"]);
        register(&mut run, "frog_variant", &["cold"]);
        spawn(&mut run, kind);
        assert_eq!(
            run.play(
                newer::SET_ENTITY_DATA,
                &data(&[value(index, serializer, var(sent))])
            ),
            [(
                older::SET_ENTITY_DATA,
                data(&[value(index, target, var(expected))])
            )],
            "{kind}"
        );
    }
}

fn register(run: &mut Run, registry: &str, keys: &[&str]) {
    use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
    use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
    use mcrs_minecraft_protocol_clientbound::packet_ids::v770::configuration_clientbound;
    use mcrs_minecraft_protocol_translation_core::Phase;
    use mcrs_minecraft_resource::ResourceLocation;

    let name = format!("minecraft:{registry}");
    let keys: Vec<String> = keys.iter().map(|key| format!("minecraft:{key}")).collect();
    let body = encoded(ClientboundRegistryData {
        registry: ResourceLocation::read(&name).unwrap(),
        entries: keys
            .iter()
            .map(|key| Entry {
                id: ResourceLocation::read(key).unwrap(),
                data: Some(std::borrow::Cow::Owned(
                    NbtTag::Compound(NbtCompound::new()),
                )),
            })
            .collect(),
    });
    run.frames(
        Phase::Configuration,
        false,
        configuration_clientbound::REGISTRY_DATA,
        &body,
    );
}

#[test]
fn a_splash_potion_spawns_as_the_older_potion() {
    assert_eq!(
        Run::new().play(newer::ADD_ENTITY, &add(NEWER, "splash_potion")),
        [(older::ADD_ENTITY, add(OLDER, "potion"))]
    );
}

#[test]
fn the_block_of_a_minecart_is_shown_with_its_offset() {
    let block = |protocol| var(state(protocol, "stone"));
    let mut run = Run::new();
    spawn(&mut run, "minecart");
    assert_eq!(
        run.play(
            newer::SET_ENTITY_DATA,
            &data(&[value(11, 15, block(NEWER)), value(12, 1, var(9))])
        ),
        [(
            older::SET_ENTITY_DATA,
            data(&[
                value(11, 1, block(OLDER)),
                value(13, 8, vec![1]),
                value(12, 1, var(9))
            ])
        )]
    );
}

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;

use crate::run::{NEWER, OLDER, Run, encoded, id, item, stack, var};

fn slot(protocol: i32, key: &str) -> Vec<u8> {
    var(id(protocol, "slot_display", key))
}

fn item_slot(protocol: i32, key: &str) -> Vec<u8> {
    [slot(protocol, "item"), item(protocol, key)].concat()
}

fn trim_slot(protocol: i32, pattern: Vec<u8>) -> Vec<u8> {
    [
        slot(protocol, "smithing_trim"),
        item_slot(protocol, "stick"),
        item_slot(protocol, "diamond"),
        pattern,
    ]
    .concat()
}

fn direct_pattern() -> Vec<u8> {
    [
        var(0),
        encoded("minecraft:coast"),
        encoded(NbtTag::String("t".to_string())),
        vec![0],
    ]
    .concat()
}

#[test]
fn a_smithing_recipe_shows_its_template_as_the_pattern() {
    let recipe = |protocol, template: &str, result| {
        [
            var(3),
            var(id(protocol, "recipe_display", "smithing")),
            item_slot(protocol, template),
            slot(protocol, "empty"),
            slot(protocol, "empty"),
            result,
            item_slot(protocol, "smithing_table"),
        ]
        .concat()
    };
    let composite =
        |protocol, inner: Vec<u8>| [slot(protocol, "composite"), var(1), inner].concat();
    for pattern in [var(4), direct_pattern()] {
        let mut run = Run::new();
        assert_eq!(
            run.send(
                false,
                newer::PLACE_GHOST_RECIPE,
                &recipe(
                    NEWER,
                    "blue_egg",
                    composite(NEWER, trim_slot(NEWER, pattern)),
                ),
            ),
            recipe(
                OLDER,
                "egg",
                composite(OLDER, trim_slot(OLDER, item_slot(OLDER, "egg"))),
            )
        );
        assert_eq!(run.session.counters.degraded, 0);
    }
}

#[test]
fn recipes_list_each_item_one_time() {
    let recipes = |protocol, listed: &[&str], pattern| {
        let count = i32::try_from(listed.len()).unwrap();
        let items: Vec<u8> = listed.iter().flat_map(|key| item(protocol, key)).collect();
        [
            var(1),
            encoded("minecraft:smithing_base"),
            var(count),
            items.clone(),
            var(1),
            var(count + 1),
            items,
            trim_slot(protocol, pattern),
        ]
        .concat()
    };
    let mut run = Run::new();
    assert_eq!(
        run.send(
            false,
            newer::UPDATE_RECIPES,
            &recipes(NEWER, &["blue_egg", "stick", "brown_egg", "egg"], var(1)),
        ),
        recipes(OLDER, &["egg", "stick"], slot(OLDER, "empty"))
    );
    assert_eq!(run.session.counters.degraded, 1);
}

#[test]
fn an_advancement_packet_loses_its_last_boolean() {
    for (shows, degraded) in [(1, 0), (0, 1)] {
        let text = || encoded(NbtTag::String("t".to_string()));
        let packet = |protocol, dyed: Vec<u8>, tail: Vec<u8>| {
            [
                vec![0, 1],
                encoded("minecraft:a"),
                vec![0, 1],
                text(),
                text(),
                stack(protocol, "stick", &vec![("dyed_color", dyed)], &[]),
                var(0),
                vec![0; 4],
                vec![0; 8],
                var(0),
                vec![0],
                var(0),
                var(0),
                tail,
            ]
            .concat()
        };
        let mut run = Run::new();
        assert_eq!(
            run.send(
                false,
                newer::UPDATE_ADVANCEMENTS,
                &packet(NEWER, encoded(7i32), vec![shows]),
            ),
            packet(OLDER, encoded((7i32, true)), vec![])
        );
        assert_eq!(run.session.counters.degraded, degraded);
    }
}

#[test]
fn a_merchant_cost_hides_the_default_of_its_item() {
    let offers = |protocol, components: Vec<u8>| {
        [
            var(1),
            var(1),
            item(protocol, "music_disc_ward"),
            var(2),
            components,
            stack(protocol, "stick", &vec![], &[]),
            vec![0],
            vec![0; 25],
            vec![1, 2, 3, 4],
        ]
        .concat()
    };
    let component = crate::run::component;
    let hidden = [
        var(1),
        component(NEWER, "tooltip_display"),
        vec![0, 1],
        component(NEWER, "jukebox_playable"),
    ]
    .concat();
    let expected = [
        var(1),
        component(OLDER, "jukebox_playable"),
        encoded((false, "minecraft:ward", false)),
    ]
    .concat();
    assert_eq!(
        Run::new().send(false, newer::MERCHANT_OFFERS, &offers(NEWER, hidden)),
        offers(OLDER, expected)
    );
}

#[test]
fn a_creaking_heart_is_active_when_it_is_awake() {
    const NEWER_FIRST: u32 = 2920;
    const OLDER_FIRST: u32 = 2917;
    let run = Run::new();
    let newer = |axis: u32, state: u32, natural: u32| NEWER_FIRST + axis * 6 + state * 2 + natural;
    let older =
        |active: u32, axis: u32, natural: u32| OLDER_FIRST + active * 6 + axis * 2 + natural;
    for (state, active) in [(0, 1), (1, 1), (2, 0)] {
        for axis in 0..3 {
            for natural in 0..2 {
                assert_eq!(
                    run.hop.down.block_state.get(newer(axis, state, natural)),
                    Some(older(active, axis, natural)),
                    "{axis} {state} {natural}"
                );
            }
        }
    }
}

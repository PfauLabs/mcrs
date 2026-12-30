use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation_core::{Malformed, Settings, TranslateError};

use crate::driver::{Driver, Packet, id, var_int};

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;

pub fn claim(item: i32, count: i32, values: &[(i32, i32)], removals: &[i32]) -> Vec<u8> {
    let mut out = vec![PRESENT];
    out.extend(var_int(item));
    out.extend(var_int(count));
    out.extend(var_int(i32::try_from(values.len()).unwrap()));
    for (component, hash) in values {
        out.extend(var_int(*component));
        out.extend(hash.to_be_bytes());
    }
    out.extend(var_int(i32::try_from(removals.len()).unwrap()));
    for component in removals {
        out.extend(var_int(*component));
    }
    out
}

pub fn click_head() -> Vec<u8> {
    [var_int(3), var_int(41), vec![0x00, 0x05, 0x01], var_int(0)].concat()
}

pub fn click(carried: &[u8]) -> Vec<u8> {
    [click_head(), var_int(0), carried.to_vec()].concat()
}

pub fn click_result(carried: &[u8]) -> Result<Vec<Packet>, TranslateError> {
    Driver::play(Settings::default()).up(
        serverbound_v777::play_serverbound::CONTAINER_CLICK,
        &click(carried),
    )
}

#[test]
fn player_action_moves_the_actions_after_release_use_item() {
    let tail = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x05];
    for (from, to) in [(0, 0), (6, 6), (7, 8), (8, 9)] {
        let body = [var_int(from), tail.to_vec()].concat();
        let expected = [var_int(to), tail.to_vec()].concat();
        assert_eq!(
            Driver::play(Settings::default())
                .up(serverbound_v777::play_serverbound::PLAYER_ACTION, &body),
            Ok(vec![(
                serverbound_v778::play_serverbound::PLAYER_ACTION,
                expected
            )]),
            "action {from}"
        );
    }
    let body = [var_int(9), tail.to_vec()].concat();
    assert_eq!(
        Driver::play(Settings::default())
            .up(serverbound_v777::play_serverbound::PLAYER_ACTION, &body),
        Err(TranslateError::Malformed(Malformed::Body)),
        "an action that 26.3 does not have is refused"
    );
}

#[test]
fn claims_map_by_key_and_unsafe_values_never_match() {
    let item = |protocol, key| id(protocol, "item", key);
    let component = |protocol, key| id(protocol, "data_component_type", key);
    let (apple, native_apple) = (item(777, "apple"), item(778, "apple"));
    let consumable = (component(777, "consumable"), component(778, "consumable"));
    let lore = (component(777, "lore"), component(778, "lore"));
    let never_match = [
        vec![PRESENT],
        var_int(native_apple),
        var_int(0),
        var_int(0),
        var_int(0),
    ]
    .concat();
    let cases = [
        (
            claim(apple, 2, &[(consumable.0, 5)], &[]),
            never_match.clone(),
            1,
        ),
        (
            claim(apple, 2, &[], &[consumable.0]),
            claim(native_apple, 2, &[], &[consumable.1]),
            0,
        ),
        (
            claim(apple, 2, &[(lore.0, 9)], &[]),
            claim(native_apple, 2, &[(lore.1, 9)], &[]),
            0,
        ),
    ];
    let unsafe_values = [
        "equippable",
        "use_remainder",
        "charged_projectiles",
        "bundle_contents",
        "pot_decorations",
        "container",
        "sulfur_cube_content",
        "lock",
        "can_break",
        "can_place_on",
        "entity_data",
        "block_entity_data",
        "bees",
    ]
    .map(|key| {
        let value = [(component(777, key), 4)];
        (claim(apple, 2, &value, &[]), never_match.clone(), 1)
    });
    let safe_values = ["bucket_entity_data", "custom_data"].map(|key| {
        (
            claim(apple, 2, &[(component(777, key), 4)], &[]),
            claim(native_apple, 2, &[(component(778, key), 4)], &[]),
            0,
        )
    });
    for (carried, expected_carried, resynced) in
        cases.into_iter().chain(unsafe_values).chain(safe_values)
    {
        let body = [click_head(), var_int(1), vec![0x00, 0x05, ABSENT], carried].concat();
        let expected = [
            click_head(),
            var_int(1),
            vec![0x00, 0x05, ABSENT],
            expected_carried,
        ]
        .concat();
        let mut driver = Driver::play(Settings::default());
        assert_eq!(
            driver.up(serverbound_v777::play_serverbound::CONTAINER_CLICK, &body),
            Ok(vec![(
                serverbound_v778::play_serverbound::CONTAINER_CLICK,
                expected
            )])
        );
        assert_eq!(driver.counters().resynced, resynced);
    }
}

#[test]
fn claims_that_do_not_decode_in_the_older_form_close_the_session() {
    let apple = id(777, "item", "apple");
    for carried in [
        claim(1658, 3, &[(45, -7)], &[46]),
        claim(apple, 1, &[(122, 5)], &[]),
    ] {
        let mut driver = Driver::play(Settings::default());
        assert!(
            driver
                .up(
                    serverbound_v777::play_serverbound::CONTAINER_CLICK,
                    &click(&carried)
                )
                .is_err(),
            "an unknown id is a decode error"
        );
        assert_eq!(driver.counters().resynced, 0);
    }
}

#[test]
fn container_click_with_a_cut_claim_is_malformed() {
    let mut body = [
        var_int(0),
        var_int(1),
        vec![0x00, 0x00, 0x00],
        var_int(0),
        var_int(1),
        vec![0x00, 0x00],
    ]
    .concat();
    body.extend(claim(12, 3, &[(45, -7)], &[]));
    body.truncate(body.len() - 2);
    assert_eq!(
        Driver::play(Settings::default())
            .up(serverbound_v777::play_serverbound::CONTAINER_CLICK, &body),
        Err(TranslateError::Malformed(Malformed::Body))
    );
}

#[test]
fn creative_slot_stacks_take_the_778_item_ids_and_keep_substitutes() {
    const APPLE: [i32; 2] = [1007, 1030];
    const SNOWBALL: [i32; 2] = [1132, 1155];
    let stack = |item: i32| [var_int(2), var_int(item), vec![0, 0]].concat();
    for [from, to] in [APPLE, SNOWBALL] {
        let body = [vec![0x00, 0x24], stack(from)].concat();
        let expected = [vec![0x00, 0x24], stack(to)].concat();
        assert_eq!(
            Driver::play(Settings::default()).up(
                serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
                &body
            ),
            Ok(vec![(
                serverbound_v778::play_serverbound::SET_CREATIVE_MODE_SLOT,
                expected
            )])
        );
    }
}

#[test]
fn creative_slot_with_an_unreadable_stack_is_refused() {
    let body = [vec![0x00, 0x24], var_int(1)].concat();
    assert!(
        Driver::play(Settings::default())
            .up(
                serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
                &body
            )
            .is_err(),
        "the session closes on a stack that does not translate"
    );
}

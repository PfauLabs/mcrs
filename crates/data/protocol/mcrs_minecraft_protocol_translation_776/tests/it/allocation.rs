use crate::components::newer_id;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_translation_776::State;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, Settings,
};
use mcrs_test_alloc::allocations;

use crate::chunk::{chunk_body, masks, no_arrays, pack, schema, single_biomes, var_int};
use crate::driver::{hop_down, id};

#[test]
fn a_warm_chunk_translates_without_allocating() {
    let cells: Vec<u16> = (0..4096u16).map(|cell| cell % 300 + 1).collect();
    let indices: Vec<u16> = (0..4096u16).map(|cell| cell % 16).collect();
    let palette: Vec<u8> = (1..=16).flat_map(var_int_of).collect();
    let sections = [
        vec![0x10, 0, 0, 0],
        vec![16],
        pack(16, &cells),
        single_biomes(),
        vec![0x10, 0, 0, 0],
        vec![4],
        var_int(16),
        palette,
        pack(4, &indices),
        single_biomes(),
    ]
    .concat();
    let light = [masks([&[0xFF, 0x01], &[0x06, 0x3C], &[], &[]]), no_arrays()].concat();
    let body = chunk_body(&sections, &[], 0, &light);

    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    let mut buf = Vec::new();
    let mut run = |buf: &mut Vec<u8>| {
        buf.clear();
        hop_down(
            &hop,
            &mut state,
            &mut State::default(),
            Phase::Game,
            Frame {
                id: clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
                body: &body,
            },
            Records { buf },
        )
        .unwrap();
    };
    run(&mut buf);
    run(&mut buf);

    let before = allocations();
    run(&mut buf);
    assert_eq!(allocations() - before, 0);
}

fn var_int_of(value: i32) -> Vec<u8> {
    var_int(value)
}

#[test]
fn a_warm_entity_data_packet_translates_without_allocating() {
    let body = [
        var_int(4),
        vec![0, 0, 0x20],
        vec![1, 1, 0],
        vec![8],
        var_int(43),
        var_int(3),
        vec![0xFF],
    ]
    .concat();
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    let mut buf = Vec::new();
    let mut run = |buf: &mut Vec<u8>| {
        buf.clear();
        hop_down(
            &hop,
            &mut state,
            &mut State::default(),
            Phase::Game,
            Frame {
                id: clientbound_v777::play_clientbound::SET_ENTITY_DATA,
                body: &body,
            },
            Records { buf },
        )
        .unwrap();
    };
    run(&mut buf);
    run(&mut buf);

    let before = allocations();
    run(&mut buf);
    assert_eq!(allocations() - before, 0);
}

#[test]
fn a_warm_chat_that_names_hover_event_in_its_content_passes_without_allocating() {
    let content = b"hover_event";
    let text = [
        &[10, 8, 0, 4][..],
        b"text",
        &(content.len() as u16).to_be_bytes(),
        content,
        &[0],
    ]
    .concat();
    let body = [text, vec![0]].concat();
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    let mut buf = Vec::new();
    let mut run = |buf: &mut Vec<u8>| {
        buf.clear();
        let translated = hop_down(
            &hop,
            &mut state,
            &mut State::default(),
            Phase::Game,
            Frame {
                id: clientbound_v777::play_clientbound::SYSTEM_CHAT,
                body: &body,
            },
            Records { buf },
        )
        .unwrap();
        assert_eq!(translated, Translated::Unchanged);
    };
    run(&mut buf);
    run(&mut buf);
    assert!(buf.is_empty());

    let before = allocations();
    run(&mut buf);
    assert_eq!(allocations() - before, 0);
}

#[test]
fn a_warm_container_slot_translates_without_allocating() {
    let cushion = id(777, "minecraft:item", "minecraft:white_cushion");
    let body = [
        var_int(2),
        var_int(7),
        vec![0, 36],
        var_int(1),
        var_int(cushion),
        var_int(2),
        var_int(1),
        var_int(i32::from(newer_id(DataComponentType::MaxStackSize))),
        var_int(8),
        var_int(i32::from(newer_id(DataComponentType::RepairCost))),
        var_int(3),
        var_int(i32::from(newer_id(DataComponentType::Equippable))),
    ]
    .concat();
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    let mut buf = Vec::new();
    let mut run = |buf: &mut Vec<u8>| {
        buf.clear();
        let translated = hop_down(
            &hop,
            &mut state,
            &mut State::default(),
            Phase::Game,
            Frame {
                id: clientbound_v777::play_clientbound::CONTAINER_SET_SLOT,
                body: &body,
            },
            Records { buf },
        )
        .unwrap();
        assert_eq!(translated, Translated::Written);
    };
    run(&mut buf);
    run(&mut buf);
    assert!(!buf.is_empty());

    let before = allocations();
    run(&mut buf);
    assert_eq!(allocations() - before, 0);
}

#[test]
fn a_warm_trade_list_with_a_required_component_translates_without_allocating() {
    let cost = [
        var_int(id(777, "minecraft:item", "minecraft:emerald")),
        var_int(3),
        var_int(1),
        var_int(i32::from(newer_id(DataComponentType::CustomName))),
        vec![8, 0, 4],
        b"Coin".to_vec(),
    ]
    .concat();
    let result = [
        var_int(1),
        var_int(id(777, "minecraft:item", "minecraft:diamond")),
        var_int(0),
        var_int(0),
    ]
    .concat();
    let body = [
        var_int(2),
        var_int(1),
        cost,
        result,
        vec![0],
        vec![0; 25],
        vec![1, 0, 0, 1, 0],
    ]
    .concat();
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    let mut buf = Vec::new();
    let mut run = |buf: &mut Vec<u8>| {
        buf.clear();
        let translated = hop_down(
            &hop,
            &mut state,
            &mut State::default(),
            Phase::Game,
            Frame {
                id: clientbound_v777::play_clientbound::MERCHANT_OFFERS,
                body: &body,
            },
            Records { buf },
        )
        .unwrap();
        assert_eq!(translated, Translated::Written);
    };
    run(&mut buf);
    run(&mut buf);

    let before = allocations();
    run(&mut buf);
    assert_eq!(allocations() - before, 0);
}

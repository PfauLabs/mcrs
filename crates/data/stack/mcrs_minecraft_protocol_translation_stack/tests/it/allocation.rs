use std::collections::BTreeMap;

use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_translation_776::{down, session_down};
use mcrs_minecraft_protocol_translation_core::ids::v777;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};
use mcrs_test_alloc::allocations;

fn schema(protocol: i32) -> Schema {
    Schema::of(protocol).unwrap()
}

fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/registries.json",
        env!("MCRS_WORKSPACE_ROOT")
    );
    let registries: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let at = registries[registry].iter().position(|other| other == key);
    i32::try_from(at.unwrap()).unwrap()
}

#[test]
fn a_warm_container_slot_translates_without_allocating() {
    use mcrs_minecraft_protocol_translation_776::registry_ids::v777::data_component_type as component;

    let cushion = id(777, "minecraft:item", "minecraft:white_cushion");
    let body = [
        var_int(2),
        var_int(7),
        vec![0, 36],
        var_int(1),
        var_int(cushion),
        var_int(2),
        var_int(1),
        var_int(i32::from(component::MAX_STACK_SIZE)),
        var_int(8),
        var_int(i32::from(component::REPAIR_COST)),
        var_int(3),
        var_int(i32::from(component::EQUIPPABLE)),
    ]
    .concat();
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default(), schema(777), schema(776)).unwrap();
    let mut buf = Vec::new();
    let mut run = |buf: &mut Vec<u8>| {
        buf.clear();
        let translated = session_down(
            &hop,
            &mut state,
            Phase::Game,
            Frame {
                id: v777::play_clientbound::CONTAINER_SET_SLOT,
                body: &body,
            },
            &mut Records { buf },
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
    let id = |registry: &str, key: &str| id(777, registry, key);
    let cost = [
        var_int(id("minecraft:item", "minecraft:emerald")),
        var_int(3),
        var_int(1),
        var_int(id("minecraft:data_component_type", "minecraft:custom_name")),
        vec![8, 0, 4],
        b"Coin".to_vec(),
    ]
    .concat();
    let result = [
        var_int(1),
        var_int(id("minecraft:item", "minecraft:diamond")),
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
        let translated = down(
            &hop,
            &mut state,
            Phase::Game,
            Frame {
                id: v777::play_clientbound::MERCHANT_OFFERS,
                body: &body,
            },
            &mut Records { buf },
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

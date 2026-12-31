use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_health::InitialHealth;
use mcrs_minecraft_engine_health::spawn_health;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

use crate::server::click::joined;
use crate::server::click::sent;
use crate::server::fixture::STONE;
use crate::server::fixture::app;
use crate::server::fixture::dropped;
use crate::server::fixture::patched_stone;
use crate::server::fixture::slot_stack;
use crate::server::fixture::stacks;

pub(crate) fn send(world: &mut World, player: Entity, slot: i16, kind: Kind, count: u8) {
    let mut body = slot.to_be_bytes().to_vec();
    let id = u8::try_from(kind.0).expect("a test item id fits one VarInt byte");
    if count == 0 {
        body.push(0);
    } else {
        body.extend([count, id, 0, 0]);
    }
    world.trigger(Received::<ServerboundSetCreativeModeSlot>::new(
        player,
        body.into(),
    ));
    world.flush();
}

#[test]
fn inv_cre_004_the_creative_packet_sets_an_entry_after_its_checks() {
    struct Case {
        name: &'static str,
        mode: GameMode,
        slot: i16,
        count: u8,
        inventory: Vec<(usize, Kind, u8)>,
        dropped: Vec<(Kind, u8, i16)>,
        sent: Vec<&'static str>,
    }
    let cases = [
        Case {
            name: "set of the hotbar",
            mode: GameMode::Creative,
            slot: 36,
            count: 3,
            inventory: vec![(0, STONE, 3)],
            dropped: vec![],
            sent: vec![],
        },
        Case {
            name: "set of the empty stack",
            mode: GameMode::Creative,
            slot: 36,
            count: 0,
            inventory: vec![],
            dropped: vec![],
            sent: vec![],
        },
        Case {
            name: "set of an armour slot past its filter and limit",
            mode: GameMode::Creative,
            slot: 8,
            count: 64,
            inventory: vec![(0, STONE, 5), (36, STONE, 64)],
            dropped: vec![],
            sent: vec![],
        },
        Case {
            name: "creative drop",
            mode: GameMode::Creative,
            slot: -1,
            count: 3,
            inventory: vec![(0, STONE, 5)],
            dropped: vec![(STONE, 3, 40)],
            sent: vec![],
        },
        Case {
            name: "not in creative mode",
            mode: GameMode::Survival,
            slot: 36,
            count: 3,
            inventory: vec![(0, STONE, 5)],
            dropped: vec![],
            sent: vec!["slot 36 1x5 state 2"],
        },
        Case {
            name: "count above the maximum stack size",
            mode: GameMode::Creative,
            slot: 36,
            count: 65,
            inventory: vec![(0, STONE, 5)],
            dropped: vec![],
            sent: vec!["slot 36 1x5 state 2"],
        },
        Case {
            name: "the craft result",
            mode: GameMode::Creative,
            slot: 0,
            count: 3,
            inventory: vec![(0, STONE, 5)],
            dropped: vec![],
            sent: vec!["slot 0 empty state 2"],
        },
        Case {
            name: "past the last entry",
            mode: GameMode::Creative,
            slot: 46,
            count: 3,
            inventory: vec![(0, STONE, 5)],
            dropped: vec![],
            sent: vec![],
        },
    ];
    for case in cases {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        world.entity_mut(player).insert(PlayerGameMode(case.mode));

        send(world, player, case.slot, STONE, case.count);
        world.run_schedule(FixedUpdate);

        assert_eq!(stacks(world, player), case.inventory, "{}", case.name);
        assert_eq!(dropped(world), case.dropped, "{}", case.name);
        assert_eq!(sent(world), case.sent, "{}", case.name);
    }
}

#[test]
fn pld_dev_008_a_dead_player_sets_no_creative_slot_and_drops_nothing() {
    for slot in [36, -1] {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        world
            .entity_mut(player)
            .insert(PlayerGameMode(GameMode::Creative));
        spawn_health(world.commands().entity(player), InitialHealth::new(0.0));
        world.flush();

        send(world, player, slot, STONE, 3);
        world.run_schedule(FixedUpdate);

        assert_eq!(stacks(world, player), [(0, STONE, 5)], "slot {slot}");
        assert_eq!(dropped(world), [], "slot {slot}");
        assert_eq!(sent(world), Vec::<String>::new(), "slot {slot}");
    }
}

#[test]
fn inv_cre_004_the_creative_packet_sets_a_stack_with_its_patch() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    world
        .entity_mut(player)
        .insert(PlayerGameMode(GameMode::Creative));
    let mut body = 36_i16.to_be_bytes().to_vec();
    let names = RegistryNames::new(
        world.resource::<CurrentRegistries>(),
        world.resource::<ItemTable>(),
    );
    let mut bytes = Vec::new();
    let stack = WireStackWithLength::write(Some(patched_stone().as_template()), &names, &mut bytes)
        .expect("the stack encodes");
    body.extend_from_slice(stack.bytes());
    world.trigger(Received::<ServerboundSetCreativeModeSlot>::new(
        player,
        body.into(),
    ));
    world.flush();

    world.run_schedule(FixedUpdate);

    assert_eq!(
        slot_stack(world, player, 0),
        Some(patched_stone()),
        "the set stack holds the patch"
    );
}

#[test]
fn inv_cre_007_a_stack_whose_name_hovers_an_unreadable_item_disconnects() {
    let shown = |id: &str| {
        format!(
            r#"{{"text": "x", "hover_event": {{"action": "show_item", "id": "minecraft:{id}"}}}}"#
        )
    };
    let nested = |id: &str| {
        format!(
            r#"{{"text": "x", "hover_event": {{"action": "show_text", "value": {}}}}}"#,
            shown(id)
        )
    };
    let cases = [
        (GameMode::Creative, shown("no_such_item"), false),
        (GameMode::Creative, nested("no_such_item"), false),
        (GameMode::Survival, shown("no_such_item"), false),
        (GameMode::Creative, shown("dirt"), true),
        (GameMode::Creative, nested("dirt"), true),
    ];
    for (mode, name, taken) in cases {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        world.entity_mut(player).insert(PlayerGameMode(mode));
        let mut text = Vec::new();
        NbtTag::Compound(parse_compound(&name).expect("a text"))
            .encode(&mut text)
            .expect("the text encodes");
        let kind = DataComponentType::CustomName.id().number();
        let mut body = 36_i16.to_be_bytes().to_vec();
        body.push(1);
        VarInt(i32::from(STONE.0))
            .encode(&mut body)
            .expect("the item");
        body.extend([1, 0]);
        VarInt(i32::from(kind)).encode(&mut body).expect("the type");
        VarInt(i32::try_from(text.len()).expect("a short text"))
            .encode(&mut body)
            .expect("the length");
        body.extend(text);
        world.trigger(Received::<ServerboundSetCreativeModeSlot>::new(
            player,
            body.into(),
        ));
        world.flush();

        world.run_schedule(FixedUpdate);

        let set = slot_stack(world, player, 0).is_some_and(|stack| !stack.patch().is_empty());
        assert_eq!(set, taken, "{name}");
        let expected: &[&str] = if taken {
            &[]
        } else {
            assert_eq!(stacks(world, player), [(0, STONE, 5)], "{name}");
            &["disconnect MalformedPacket"]
        };
        assert_eq!(sent(world), expected, "{name}");
    }
}

#[test]
fn ien_spn_007_the_creative_drop_counter_limits_a_burst() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    world
        .entity_mut(player)
        .insert(PlayerGameMode(GameMode::Creative));

    for _ in 0..75 {
        send(world, player, -1, STONE, 1);
    }
    world.run_schedule(FixedUpdate);
    assert_eq!(dropped(world).len(), 74);

    world.resource_mut::<BirthClock>().0 += 1;
    send(world, player, -1, STONE, 1);
    world.run_schedule(FixedUpdate);
    assert_eq!(
        dropped(world).len(),
        75,
        "one tick later the counter is below 1480 and admits one more drop"
    );
}

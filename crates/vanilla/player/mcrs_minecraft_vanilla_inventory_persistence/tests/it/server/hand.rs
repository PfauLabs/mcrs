use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_entity::EquipmentCommandsExt;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_inventory_server_sync::InventoryEquipmentPlugin;
use mcrs_minecraft_inventory_server_sync::InventoryServerSet;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;
use mcrs_schedule_fixtures::ambiguous_schedule;
use mcrs_voxel::BlockPos;

use crate::server::click::joined;
use crate::server::click::sent;
use crate::server::fixture::DIRT;
use crate::server::fixture::STONE;
use crate::server::fixture::app;
use crate::server::fixture::build_dimension_plugins;
use crate::server::fixture::dropped;
use crate::server::fixture::put;
use crate::server::fixture::stacks;

fn act(world: &mut World, player: Entity, action: PlayerAction) {
    let packet = ServerboundPlayerAction {
        action,
        pos: BlockPos::new(0, 0, 0),
        direction: Direction::Down,
        sequence: VarInt(0),
    };
    let mut body = Vec::new();
    packet.encode(&mut body).expect("the packet encodes");
    world.trigger(Received::<ServerboundPlayerAction>::new(
        player,
        body.into(),
    ));
    world.flush();
    world.run_schedule(FixedUpdate);
}

#[test]
fn inv_sel_004_a_drop_key_throws_from_the_selected_slot() {
    struct Case {
        action: PlayerAction,
        hand: Vec<(usize, Kind, u8)>,
        dropped: Vec<(Kind, u8, i16)>,
        sent: Vec<&'static str>,
    }
    let cases = [
        Case {
            action: PlayerAction::DropItem,
            hand: vec![(0, STONE, 4)],
            dropped: vec![(STONE, 1, 40)],
            sent: vec!["slot 36 1x4 state 2"],
        },
        Case {
            action: PlayerAction::DropAllItems,
            hand: vec![],
            dropped: vec![(STONE, 5, 40)],
            sent: vec!["slot 36 empty state 2"],
        },
    ];
    for case in cases {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);

        act(world, player, case.action);

        assert_eq!(stacks(world, player), case.hand, "{:?}", case.action);
        assert_eq!(dropped(world), case.dropped, "{:?}", case.action);
        assert_eq!(sent(world), case.sent, "{:?}", case.action);
    }
}

#[test]
fn inv_sel_005_the_hand_swap_exchanges_the_hands() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);

    act(world, player, PlayerAction::SwapItemWithOffhand);

    assert_eq!(stacks(world, player), [(40, STONE, 5)]);
    assert_eq!(
        sent(world),
        ["slot 36 empty state 2", "slot 45 1x5 state 3"]
    );
}

#[test]
fn inv_sel_006_a_rejected_hand_swap_resends_both_hands() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let stone = ItemStack::new(STONE, Count::new(5).expect("a count above 0"));
    let mut hotbar_only = vec![None; 9];
    hotbar_only[0] = Some(stone);
    world.commands().entity(player).load_inventory(hotbar_only);
    world.flush();

    act(world, player, PlayerAction::SwapItemWithOffhand);

    assert_eq!(stacks(world, player), [(0, STONE, 5)]);
    assert_eq!(
        sent(world),
        ["slot 36 1x5 state 2", "slot 45 empty state 3"]
    );
}

#[test]
fn pld_dth_003_a_client_that_is_not_loaded_drops_and_swaps_nothing() {
    for action in [
        PlayerAction::DropItem,
        PlayerAction::DropAllItems,
        PlayerAction::SwapItemWithOffhand,
    ] {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        world.entity_mut(player).insert(UnloadedClient::default());

        act(world, player, action);

        assert_eq!(stacks(world, player), [(0, STONE, 5)], "{action:?}");
        assert_eq!(dropped(world), [], "{action:?}");
        assert_eq!(sent(world), Vec::<String>::new(), "{action:?}");
    }
}

type Worn = Vec<(EquipmentSlot, Kind, u8)>;

fn worn(world: &World, player: Entity) -> Worn {
    let equipment = world.get::<Equipment>(player);
    EquipmentSlot::ALL
        .into_iter()
        .filter_map(|slot| {
            let stack = equipment?.get(slot)?;
            Some((slot, stack.kind, stack.count.get()))
        })
        .collect()
}

#[derive(Resource, Default)]
struct Writes(usize);

fn dressed_app() -> App {
    let mut app = app();
    app.init_resource::<Writes>()
        .add_observer(|_: On<Insert<Equipment>>, mut writes: ResMut<Writes>| writes.0 += 1);
    app.add_plugins(InventoryEquipmentPlugin);
    build_dimension_plugins(&mut app);
    app
}

#[test]
fn pld_eqp_002_a_player_wears_its_selected_slot_its_off_hand_and_its_armour() {
    let mut app = dressed_app();
    let world = app.world_mut();
    let player = joined(world);
    world.run_schedule(FixedUpdate);
    assert_eq!(worn(world, player), [(EquipmentSlot::MainHand, STONE, 5)]);

    for (index, count) in [(1, 2), (36, 3), (37, 4), (38, 5), (39, 6), (40, 7)] {
        put(world, player, index, DIRT, count);
    }
    world.entity_mut(player).insert(Selected(1));
    world.run_schedule(FixedUpdate);
    let expected = [
        (EquipmentSlot::MainHand, DIRT, 2),
        (EquipmentSlot::OffHand, DIRT, 7),
        (EquipmentSlot::Feet, DIRT, 3),
        (EquipmentSlot::Legs, DIRT, 4),
        (EquipmentSlot::Chest, DIRT, 5),
        (EquipmentSlot::Head, DIRT, 6),
    ];
    assert_eq!(worn(world, player), expected);

    assert_eq!(world.resource::<Writes>().0, 2, "one write for each change");

    let before = world.entity(player).get_change_ticks::<Equipment>();
    put(world, player, 0, DIRT, 1);
    world.run_schedule(FixedUpdate);
    let after = world.entity(player).get_change_ticks::<Equipment>();
    assert_eq!(
        after.map(|ticks| ticks.changed),
        before.map(|ticks| ticks.changed),
        "a hotbar slot that is not selected changes nothing"
    );
}

#[test]
fn pld_eqp_008_a_plugin_and_the_inventory_keep_the_slots_of_each_other() {
    let saddle = || Some(ItemTemplate::new(DIRT, Count::ONE));
    let saddled = move |players: Query<Entity, With<Player>>, mut commands: Commands| {
        for player in &players {
            commands
                .entity(player)
                .set_equipment_slot(EquipmentSlot::Saddle, saddle());
        }
    };
    let both = [
        (EquipmentSlot::MainHand, STONE, 5),
        (EquipmentSlot::Saddle, DIRT, 1),
    ];
    let mut before = dressed_app();
    before.add_systems(
        FixedUpdate,
        saddled.before_ignore_deferred(InventoryServerSet::Sync),
    );
    let mut after = dressed_app();
    after.add_systems(
        FixedUpdate,
        saddled.after_ignore_deferred(InventoryServerSet::Sync),
    );
    for mut app in [before, after] {
        let world = app.world_mut();
        let player = joined(world);
        world.run_schedule(FixedUpdate);
        assert_eq!(worn(world, player), both);
    }

    let mut app = dressed_app();
    let world = app.world_mut();
    let player = joined(world);
    world.run_schedule(FixedUpdate);
    let mut replaced = Equipment::default();
    replaced.set(EquipmentSlot::Saddle, saddle());
    world.entity_mut(player).insert(replaced);
    world.run_schedule(FixedUpdate);
    assert_eq!(
        worn(world, player),
        both,
        "the engine restores its slots after a write of the whole value"
    );
    world.entity_mut(player).remove::<Equipment>();
    world.run_schedule(FixedUpdate);
    assert_eq!(worn(world, player), both[..1]);
}

#[test]
fn pld_eqp_008_without_the_plugin_the_inventory_does_not_change_the_equipment() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    world.run_schedule(FixedUpdate);
    assert_eq!(worn(world, player), []);
}

#[test]
fn pld_eqp_004_the_equipment_has_its_place_in_the_tick_without_the_inventory_packets() {
    let mut app = App::new();
    app.add_plugins(InventoryEquipmentPlugin);
    build_dimension_plugins(&mut app);
    app.add_systems(
        FixedUpdate,
        (
            (|mut selected: Query<&mut Selected>| {
                for mut selected in &mut selected {
                    selected.set_if_neq(Selected(1));
                }
            })
            .in_set(TickSet::Project),
            (|_: Query<&mut Selected>| {}).in_set(TickSet::Output),
        )
            .chain(),
    );
    let ambiguity = ambiguous_schedule("the equipment", app.world_mut(), FixedUpdate);
    assert_eq!(ambiguity, None);
}

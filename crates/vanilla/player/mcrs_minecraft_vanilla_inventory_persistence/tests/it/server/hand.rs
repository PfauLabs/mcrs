use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;
use mcrs_voxel::BlockPos;

use crate::server::click::joined;
use crate::server::click::sent;
use crate::server::fixture::DIRT;
use crate::server::fixture::STONE;
use crate::server::fixture::app;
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

#[test]
fn pld_eqp_002_a_player_wears_its_selected_slot_its_off_hand_and_its_armour() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let worn = |world: &World| -> Vec<(EquipmentSlot, Kind, u8)> {
        let equipment = world.get::<Equipment>(player);
        EquipmentSlot::ALL
            .into_iter()
            .filter_map(|slot| {
                let stack = equipment?.get(slot)?;
                Some((slot, stack.kind, stack.count.get()))
            })
            .collect()
    };
    world.run_schedule(FixedUpdate);
    assert_eq!(worn(world), [(EquipmentSlot::MainHand, STONE, 5)]);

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
    assert_eq!(worn(world), expected);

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

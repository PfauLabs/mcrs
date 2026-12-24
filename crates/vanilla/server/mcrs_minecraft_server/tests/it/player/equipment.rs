use bevy_math::DVec3;
use mcrs_minecraft_engine_entity_motion::still_body;
use mcrs_minecraft_engine_item::{ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::ArmorStand;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEquipment;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCarriedItem;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};

use crate::host_app::decoded;
use crate::player::swing::{join_pair, saved_stack, start_swing_server, step_and_collect};

const HEAD_INDEX: u16 = 39;

fn wire(stack: &ItemStack) -> WireStack {
    let table = test_item_table();
    let names = RegistryNames::new(test_registries(), &table);
    WireStack::write(Some(stack.as_template()), &names).unwrap()
}

#[test]
fn pld_eqp_003_004_viewers_see_the_equipment_of_a_player_and_of_a_plugin_entity() {
    let mut server = start_swing_server(&[("minecraft:overworld", "minecraft:overworld")]);
    let pair = join_pair(&mut server);
    let viewers = [pair.alice, pair.bob];
    let alice = player_network_id(server.session_of(pair.alice).unwrap());
    let table = test_item_table();
    let sword = saved_stack(&table, r#"{id:"minecraft:stick"}"#);
    let head = saved_stack(
        &table,
        r#"{id:"minecraft:player_head",components:{"minecraft:profile":{name:"Steve"}}}"#,
    );
    let sent = |packets: &[_]| -> Vec<(i32, Vec<(EquipmentSlot, WireStack)>)> {
        decoded::<ClientboundSetEquipment>(packets)
            .into_iter()
            .map(|packet| (packet.entity_id.0, packet.slots))
            .collect()
    };

    let world = server.world();
    for (stack, slot) in [(&sword, 0), (&head, HEAD_INDEX)] {
        world
            .commands()
            .spawn_stack(stack.clone())
            .put_at(pair.alice_entity, slot);
    }
    world.flush();
    let packets = step_and_collect(&mut server, &viewers, 2);
    let worn = vec![
        (EquipmentSlot::MainHand, wire(&sword)),
        (EquipmentSlot::Head, wire(&head)),
    ];
    assert_eq!(sent(&packets[1]), [(alice, worn)]);
    assert_eq!(
        sent(&packets[0]),
        [],
        "PLD-EQP-004: the player itself gets no packet"
    );

    server.queue(pair.alice, &ServerboundSetCarriedItem { slot: 1 });
    let packets = step_and_collect(&mut server, &viewers, 2);
    assert_eq!(
        sent(&packets[1]),
        [(alice, vec![(EquipmentSlot::MainHand, WireStack::EMPTY)])],
        "PLD-EQP-002: the main hand is the selected hotbar slot"
    );

    let mut equipment = Equipment::default();
    equipment.set(EquipmentSlot::MainHand, Some(sword.as_template().clone()));
    server.world().spawn((
        ArmorStand,
        still_body(
            EntityUuid::from_u128(9),
            DVec3::new(2.5, 64.0, 0.5),
            OrientationState::default(),
        ),
        equipment,
    ));
    let packets = step_and_collect(&mut server, &viewers, 2);
    let stand = sent(&packets[0]);
    assert_eq!(sent(&packets[1]), stand);
    let [(stand, slots)] = &stand[..] else {
        panic!("one set_equipment for the armor stand, got {stand:?}");
    };
    assert_eq!(slots, &[(EquipmentSlot::MainHand, wire(&sword))]);

    let (_, packets) = server.join(Uuid::from_u128(303), "Charlie");
    let mut late = sent(&packets);
    late.sort_unstable_by_key(|(id, _)| *id);
    let mut expected = vec![
        (alice, vec![(EquipmentSlot::Head, wire(&head))]),
        (*stand, vec![(EquipmentSlot::MainHand, wire(&sword))]),
    ];
    expected.sort_unstable_by_key(|(id, _)| *id);
    assert_eq!(late, expected, "PLD-EQP-003: a later viewer");
}

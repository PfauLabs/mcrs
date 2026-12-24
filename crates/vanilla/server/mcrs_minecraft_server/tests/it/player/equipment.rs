use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_entity::{EquipmentCommandsExt, Transform};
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
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEquipment;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundChatCommand, ServerboundClientCommand,
    ServerboundSetCarriedItem,
};
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};

use mcrs_minecraft_server::{VanillaDeathDropsPlugin, VanillaEntityAttributesPlugin};
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;

use crate::host_app::{PlayServer, decoded, label_of};
use crate::player::swing::{
    confirm_move, join_pair, saved_stack, start_swing_server, start_swing_server_with,
    step_and_collect,
};

const HEAD_INDEX: u16 = 39;

fn wire(stack: &ItemStack) -> WireStack {
    let table = test_item_table();
    let names = RegistryNames::new(test_registries(), &table);
    WireStack::write(Some(stack.as_template()), &names).unwrap()
}

type Sent = Vec<(i32, Vec<(EquipmentSlot, WireStack)>)>;

fn sent(packets: &[PacketPayload]) -> Sent {
    decoded::<ClientboundSetEquipment>(packets)
        .into_iter()
        .map(|packet| (packet.entity_id.0, packet.slots))
        .collect()
}

fn put(server: &mut PlayServer, player: Entity, slot: u16, stack: &ItemStack) {
    let world = server.world();
    world
        .commands()
        .spawn_stack(stack.clone())
        .put_at(player, slot);
    world.flush();
}

fn run(server: &mut PlayServer, anchor: Entity, command: &str) {
    server.queue(
        anchor,
        &ServerboundChatCommand {
            command: Bounded(command),
        },
    );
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

    for (stack, slot) in [(&sword, 0), (&head, HEAD_INDEX)] {
        put(&mut server, pair.alice_entity, slot, stack);
    }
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

#[test]
fn pld_eqp_003_007_the_equipment_follows_a_death_a_respawn_a_move_and_a_new_dimension() {
    let dimensions = [
        ("minecraft:overworld", "minecraft:overworld"),
        ("minecraft:the_nether", "minecraft:the_nether"),
    ];
    let mut server = start_swing_server_with(&dimensions, |app| {
        app.add_plugins((
            VanillaEntityAttributesPlugin,
            VanillaDeathDropsPlugin,
            VanillaRespawnPlugin::default(),
        ));
    });
    let pair = join_pair(&mut server);
    let alice = player_network_id(server.session_of(pair.alice).unwrap());
    let helmet = saved_stack(&test_item_table(), r#"{id:"minecraft:iron_helmet"}"#);
    let on_head = |stack| [(alice, vec![(EquipmentSlot::Head, stack)])];

    put(&mut server, pair.alice_entity, HEAD_INDEX, &helmet);
    let packets = step_and_collect(&mut server, &[pair.bob], 2);
    assert_eq!(sent(&packets[0]), on_head(wire(&helmet)));

    run(&mut server, pair.alice, "kill @s");
    let packets = step_and_collect(&mut server, &[pair.bob], 3);
    assert_eq!(
        sent(&packets[0]),
        on_head(WireStack::EMPTY),
        "PLD-EQP-007: the drops empty the slot"
    );

    server.queue(
        pair.alice,
        &ServerboundClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
    );
    let packets = step_and_collect(&mut server, &[pair.bob], 3);
    assert_eq!(sent(&packets[0]), [], "the respawned player wears nothing");
    let player = server.player(pair.alice);
    put(&mut server, player, HEAD_INDEX, &helmet);
    let packets = step_and_collect(&mut server, &[pair.bob], 2);
    assert_eq!(sent(&packets[0]), on_head(wire(&helmet)));

    let dim = server.dim;
    let across_a_tile =
        server.world().get::<Transform>(player).unwrap().translation + DVec3::new(-32.0, 0.0, 0.0);
    confirm_move(&mut server, pair.alice, dim, across_a_tile);
    let world = server.world();
    world
        .commands()
        .entity(player)
        .set_equipment_slot(EquipmentSlot::Body, Some(helmet.as_template().clone()));
    world.flush();
    let packets = step_and_collect(&mut server, &[pair.bob], 2);
    assert_eq!(
        sent(&packets[0]),
        [(alice, vec![(EquipmentSlot::Body, wire(&helmet))])],
        "a viewer keeps the entity in the next tile"
    );

    let nether = label_of(&server.app, "minecraft:the_nether");
    let (viewer, _) = server.join_in(nether, Uuid::from_u128(404), "Nether");
    run(
        &mut server,
        pair.alice,
        "execute in minecraft:the_nether run tp @s 8 64 8",
    );
    let packets = step_and_collect(&mut server, &[viewer], 6);
    assert_eq!(
        sent(&packets[0]),
        on_head(wire(&helmet)),
        "the inventory dresses the player of the new dimension"
    );
}

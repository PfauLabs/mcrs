use bevy_app::{App, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Add, Remove};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use bevy_math::DVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, GameRules};
use mcrs_minecraft_engine_entity::{EquipmentCommandsExt, SlotLook, Transform};
use mcrs_minecraft_engine_entity_motion::still_body;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite, MotionId};
use mcrs_minecraft_engine_item::{ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::ArmorStand;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::{ItemStack, ItemTemplate};
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEquipment;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundChatCommand, ServerboundClientCommand, ServerboundPlayerAction,
    ServerboundPlayerLoaded, ServerboundSetCarriedItem,
};
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};

use mcrs_minecraft_server::{VanillaDeathDropsPlugin, VanillaEntityAttributesPlugin};
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
use mcrs_voxel::BlockPos;

use crate::host_app::{PlayServer, decoded, label_of};
use crate::player::swing::{
    confirm_move, join_pair, saved_stack, start_swing_server, start_swing_server_with,
    step_and_collect,
};

const FEET_INDEX: u16 = 36;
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

fn respawn(server: &mut PlayServer, anchor: Entity) {
    let action = ClientCommandAction::PerformRespawn;
    server.queue(anchor, &ServerboundClientCommand { action });
}

fn keep_inventory(server: &mut PlayServer, keep: bool) {
    server
        .world()
        .resource_mut::<GameRules>()
        .set(GameRule::KeepInventory, i32::from(keep));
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

    server.queue(pair.alice, &ServerboundPlayerLoaded);
    server.queue(pair.alice, &ServerboundSetCarriedItem { slot: 0 });
    step_and_collect(&mut server, &viewers, 2);
    server.queue(
        pair.alice,
        &ServerboundPlayerAction {
            action: PlayerAction::SwapItemWithOffhand,
            pos: BlockPos::new(0, 0, 0),
            direction: Direction::Down,
            sequence: VarInt(0),
        },
    );
    let packets = step_and_collect(&mut server, &viewers, 2);
    let swapped = vec![
        (EquipmentSlot::MainHand, WireStack::EMPTY),
        (EquipmentSlot::OffHand, wire(&sword)),
    ];
    assert_eq!(
        sent(&packets[1]),
        [(alice, swapped)],
        "PLD-DEV-012: one packet with the two hands"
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
        (
            alice,
            vec![
                (EquipmentSlot::OffHand, wire(&sword)),
                (EquipmentSlot::Head, wire(&head)),
            ],
        ),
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

    keep_inventory(&mut server, true);
    run(&mut server, pair.alice, "kill @s");
    let packets = step_and_collect(&mut server, &[pair.bob], 3);
    assert_eq!(
        sent(&packets[0]),
        [],
        "PLD-EQP-007: a kept inventory sends nothing"
    );
    respawn(&mut server, pair.alice);
    let packets = step_and_collect(&mut server, &[pair.bob], 3);
    assert_eq!(
        sent(&packets[0]),
        on_head(wire(&helmet)),
        "PLD-EQP-003: the respawn bundle"
    );

    keep_inventory(&mut server, false);
    run(&mut server, pair.alice, "kill @s");
    let packets = step_and_collect(&mut server, &[pair.bob], 3);
    assert_eq!(
        sent(&packets[0]),
        on_head(WireStack::EMPTY),
        "PLD-EQP-007: the drops empty the slot"
    );

    respawn(&mut server, pair.alice);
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

#[derive(Component)]
struct InMatch;

#[derive(Clone)]
struct MatchPlugin;

impl Plugin for MatchPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(|start: On<Add<InMatch>>, mut commands: Commands| {
            commands
                .entity(start.entity)
                .set_equipment_look(EquipmentSlot::Head, Some(SlotLook::Empty));
        })
        .add_observer(|end: On<Remove<InMatch>>, mut commands: Commands| {
            commands
                .entity(end.entity)
                .set_equipment_look(EquipmentSlot::Head, None);
        });
    }
}

#[derive(Component)]
struct Hat(ItemTemplate);

#[derive(Clone)]
struct HatPlugin;

impl Plugin for HatPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(
            |put_on: On<Add<Hat>>, hats: Query<&Hat>, mut commands: Commands| {
                if let Ok(Hat(hat)) = hats.get(put_on.entity) {
                    commands
                        .entity(put_on.entity)
                        .set_equipment_look(EquipmentSlot::Head, Some(SlotLook::Stack(hat.clone())))
                        .set_equipment_look(EquipmentSlot::Feet, Some(SlotLook::Empty));
                }
            },
        );
    }
}

#[test]
fn pld_eqp_009_two_plugins_change_the_look_and_the_player_keeps_what_it_wears() {
    let dimensions = [("minecraft:overworld", "minecraft:overworld")];
    let mut server = start_swing_server_with(&dimensions, |app| {
        app.add_dimension_plugin(MatchPlugin)
            .add_dimension_plugin(HatPlugin)
            .add_plugins((
                VanillaEntityAttributesPlugin,
                VanillaDeathDropsPlugin,
                VanillaRespawnPlugin::default(),
            ));
    });
    let pair = join_pair(&mut server);
    let alice = player_network_id(server.session_of(pair.alice).unwrap());
    let player = pair.alice_entity;
    let table = test_item_table();
    let [iron, gold, hat] = ["iron_helmet", "golden_helmet", "carved_pumpkin"]
        .map(|item| saved_stack(&table, &format!(r#"{{id:"minecraft:{item}"}}"#)));
    let on_head = |stack| [(alice, vec![(EquipmentSlot::Head, stack)])];
    let boots = saved_stack(&table, r#"{id:"minecraft:iron_boots"}"#);
    put(&mut server, player, FEET_INDEX, &boots);
    put(&mut server, player, HEAD_INDEX, &iron);
    step_and_collect(&mut server, &[pair.bob], 2);

    server.world().entity_mut(player).insert(InMatch);
    let packets = step_and_collect(&mut server, &[pair.bob], 2);
    assert_eq!(sent(&packets[0]), on_head(WireStack::EMPTY));

    put(&mut server, player, HEAD_INDEX, &gold);
    let packets = step_and_collect(&mut server, &[pair.bob], 2);
    assert_eq!(sent(&packets[0]), [], "a worn stack under a look");
    let worn = server.world().get::<Equipment>(player).unwrap();
    assert_eq!(worn.get(EquipmentSlot::Head), Some(gold.as_template()));

    let shown = Hat(hat.as_template().clone());
    server.world().entity_mut(player).insert(shown);
    let packets = step_and_collect(&mut server, &[pair.bob], 2);
    let hat_without_boots = vec![
        (EquipmentSlot::Feet, WireStack::EMPTY),
        (EquipmentSlot::Head, wire(&hat)),
    ];
    assert_eq!(
        sent(&packets[0]),
        [(alice, hat_without_boots)],
        "the last write"
    );

    keep_inventory(&mut server, true);
    run(&mut server, pair.alice, "kill @s");
    step_and_collect(&mut server, &[pair.bob], 3);
    respawn(&mut server, pair.alice);
    let packets = step_and_collect(&mut server, &[pair.bob], 3);
    assert_eq!(
        sent(&packets[0]),
        on_head(wire(&hat)),
        "a respawn keeps the looks"
    );
    let (charlie, packets) = server.join(Uuid::from_u128(303), "Charlie");
    assert_eq!(sent(&packets), on_head(wire(&hat)), "a later viewer");

    server.world().entity_mut(player).remove::<InMatch>();
    let packets = step_and_collect(&mut server, &[pair.bob, charlie], 2);
    for packets in &packets {
        assert_eq!(
            sent(packets),
            on_head(wire(&gold)),
            "a removal also ends the look of the other plugin, in that slot only"
        );
    }
}

#[test]
fn pld_eqp_003_a_plugin_entity_that_moves_to_another_tile_at_once_keeps_its_equipment() {
    let mut server = start_swing_server(&[("minecraft:overworld", "minecraft:overworld")]);
    let pair = join_pair(&mut server);
    let helmet = saved_stack(&test_item_table(), r#"{id:"minecraft:iron_helmet"}"#);
    let mut equipment = Equipment::default();
    equipment.set(EquipmentSlot::Head, Some(helmet.as_template().clone()));
    let world = server.world();
    let start = DVec3::new(32.5, 64.0, 0.5);
    world.add_observer(
        move |tracked: On<Add<MotionId>>, mut requests: MessageWriter<BodyRequest>| {
            let moved = BodyWrite::Position(start - DVec3::X);
            requests.write(BodyRequest::new(tracked.entity, moved));
        },
    );
    let place = still_body(EntityUuid::from_u128(9), start, OrientationState::default());
    world.spawn((ArmorStand, place, equipment));
    let packets = step_and_collect(&mut server, &[pair.bob], 3);
    let [(_, slots)] = &sent(&packets[0])[..] else {
        panic!("one set_equipment for the armor stand");
    };
    assert_eq!(slots, &[(EquipmentSlot::Head, wire(&helmet))]);
}

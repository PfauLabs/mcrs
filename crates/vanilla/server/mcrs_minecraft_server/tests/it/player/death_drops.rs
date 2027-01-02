use std::path::Path;

use crate::support::test_item_table;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_container_click::{Click, ClickKind, Clicked};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_health::RespawnRequest;
use mcrs_minecraft_engine_host::GamePauseHostPlugin;
use mcrs_minecraft_engine_inventory_menu::{MenuButtons, MenuCommandsExt, MenuParts, Menus};
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_shared::{InboundPlayerDespawn, PersistedRegistry, PersistedSnapshot};
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_tick::PauseWish;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_menu_key::menu_keys::MenuType;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundChatCommand, ServerboundClientCommand,
    ServerboundContainerClick,
};
use mcrs_minecraft_save::PlayerDat;
use mcrs_minecraft_server::{
    VanillaDeathDropsPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaItemEntityPlugin,
};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
use mcrs_minecraft_wire::{Bounded, VarInt};

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, Arrival, PlayServer};
use crate::support::{StackValue, dropped, read_stack_value, set_host};

const HEAD: u16 = 39;
const OFF_HAND: u16 = 40;
const SPECTATOR: i32 = 3;
const MENU_SLOT_OF_MAIN_3: i16 = 39;
const STONE: StackValue = StackValue {
    item: Item::Stone,
    count: 5,
};
const HELMET: StackValue = StackValue {
    item: Item::IronHelmet,
    count: 1,
};
const TORCH: StackValue = StackValue {
    item: Item::Torch,
    count: 7,
};
const START: [(u16, StackValue); 3] = [(3, STONE), (HEAD, HELMET), (OFF_HAND, TORCH)];

#[derive(Clone, Copy)]
enum Exit {
    Respawn,
    Leave,
}

struct Case {
    name: &'static str,
    keep_inventory: bool,
    game_type: i32,
    helmet_enchantment: Option<&'static str>,
    cursor_from: Option<i16>,
    held: &'static [(u16, StackValue)],
    before_removal: Option<Exit>,
    dropped_at_death: &'static [StackValue],
    dropped_at_removal: &'static [StackValue],
}

fn stack(item: Item, count: u8) -> Compound {
    let mut stack = Compound::new();
    stack.insert("id", item.as_static_str().to_owned());
    stack.insert("count", i32::from(count));
    stack
}

fn file(case: &Case) -> PlayerDat {
    let mut main = stack(STONE.item, STONE.count);
    main.insert("Slot", 3_i8);
    let mut helmet = stack(HELMET.item, HELMET.count);
    if let Some(enchantment) = case.helmet_enchantment {
        let mut levels = Compound::new();
        levels.insert(enchantment, 1);
        let mut components = Compound::new();
        components.insert("minecraft:enchantments", levels);
        helmet.insert("components", components);
    }
    let mut equipment = Compound::new();
    equipment.insert("head", helmet);
    equipment.insert("offhand", stack(TORCH.item, TORCH.count));
    let mut dat = PlayerDat::default();
    dat.root.insert("Inventory", vec![Tag::Compound(main)]);
    dat.root.insert("equipment", equipment);
    dat.root.insert("playerGameType", case.game_type);
    dat
}

fn held(world: &World, player: Entity) -> Vec<(u16, StackValue)> {
    let slots = world.get::<Slots>(player).unwrap();
    (0..)
        .zip(slots.iter())
        .filter_map(|(slot, stack)| Some((slot, read_stack_value(world, stack?))))
        .collect()
}

const CASES: [Case; 10] = [
    Case {
        name: "PLD-DRP-001: the inventory drops",
        keep_inventory: false,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: None,
        held: &[],
        before_removal: None,
        dropped_at_death: &[STONE, TORCH, HELMET],
        dropped_at_removal: &[STONE, TORCH, HELMET],
    },
    Case {
        name: "PLD-DRP-001: keep_inventory keeps the inventory",
        keep_inventory: true,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: None,
        held: &START,
        before_removal: None,
        dropped_at_death: &[],
        dropped_at_removal: &[],
    },
    Case {
        name: "PLD-DRP-002: a vanishing stack is deleted",
        keep_inventory: false,
        game_type: 0,
        helmet_enchantment: Some("minecraft:vanishing_curse"),
        cursor_from: None,
        held: &[],
        before_removal: None,
        dropped_at_death: &[STONE, TORCH],
        dropped_at_removal: &[STONE, TORCH],
    },
    Case {
        name: "PLD-DRP-002: keep_inventory keeps a vanishing stack",
        keep_inventory: true,
        game_type: 0,
        helmet_enchantment: Some("minecraft:vanishing_curse"),
        cursor_from: None,
        held: &START,
        before_removal: None,
        dropped_at_death: &[],
        dropped_at_removal: &[],
    },
    Case {
        name: "PLD-DRP-006: a spectator drops nothing",
        keep_inventory: false,
        game_type: SPECTATOR,
        helmet_enchantment: None,
        cursor_from: None,
        held: &START,
        before_removal: None,
        dropped_at_death: &[],
        dropped_at_removal: &[],
    },
    Case {
        name: "PLD-DRP-006: a spectator keeps a vanishing stack",
        keep_inventory: false,
        game_type: SPECTATOR,
        helmet_enchantment: Some("minecraft:vanishing_curse"),
        cursor_from: None,
        held: &START,
        before_removal: None,
        dropped_at_death: &[],
        dropped_at_removal: &[],
    },
    Case {
        name: "PLD-DRP-005: the cursor drops once at the removal",
        keep_inventory: false,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: Some(MENU_SLOT_OF_MAIN_3),
        held: &[],
        before_removal: None,
        dropped_at_death: &[TORCH, HELMET],
        dropped_at_removal: &[STONE, TORCH, HELMET],
    },
    Case {
        name: "PLD-DRP-005: the cursor drops also with keep_inventory",
        keep_inventory: true,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: Some(MENU_SLOT_OF_MAIN_3),
        held: &[(HEAD, HELMET), (OFF_HAND, TORCH)],
        before_removal: None,
        dropped_at_death: &[],
        dropped_at_removal: &[STONE],
    },
    Case {
        name: "PLD-DRP-005: the cursor drops once at a respawn before the removal",
        keep_inventory: false,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: Some(MENU_SLOT_OF_MAIN_3),
        held: &[],
        before_removal: Some(Exit::Respawn),
        dropped_at_death: &[TORCH, HELMET],
        dropped_at_removal: &[STONE, TORCH, HELMET],
    },
    Case {
        name: "PLD-DRP-005: the cursor drops once when the dead player leaves",
        keep_inventory: false,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: Some(MENU_SLOT_OF_MAIN_3),
        held: &[],
        before_removal: Some(Exit::Leave),
        dropped_at_death: &[TORCH, HELMET],
        dropped_at_removal: &[STONE, TORCH, HELMET],
    },
];

fn in_id_order(world: &mut World) -> Vec<StackValue> {
    let mut stacks: Vec<(MotionId, Entity)> = world
        .query_filtered::<(&MotionId, Entity), With<Dropped>>()
        .iter(world)
        .map(|(id, stack)| (*id, stack))
        .collect();
    stacks.sort_unstable();
    stacks
        .into_iter()
        .map(|(_, stack)| read_stack_value(world, stack))
        .collect()
}

fn sorted(stacks: &[StackValue]) -> Vec<StackValue> {
    let mut stacks = stacks.to_vec();
    stacks.sort_unstable();
    stacks
}

fn pick_up(server: &mut PlayServer, anchor: Entity, slot: i16) {
    server.queue(
        anchor,
        &ServerboundContainerClick {
            container_id: VarInt(0),
            state_seqno: VarInt(0),
            click: Click {
                kind: ClickKind::PickUp,
                button: 0,
                clicked: Clicked::from(slot),
            },
            changed_slots: Vec::new().into(),
            carried_item: None,
        },
    );
    server.ticks(anchor, 2);
}

fn leave_death(server: &mut PlayServer, anchor: Entity, exit: Exit) -> Vec<StackValue> {
    match exit {
        Exit::Respawn => server.queue(
            anchor,
            &ServerboundClientCommand {
                action: ClientCommandAction::PerformRespawn,
            },
        ),
        Exit::Leave => {
            let session = server.session_of(anchor).unwrap();
            let dim = server.dim;
            server.submit_to(dim, ToDim::Despawn(InboundPlayerDespawn { session }));
        }
    }
    server.ticks_to(anchor, 2, dropped).1
}

fn start(case: &Case) -> (PlayServer, Entity, Entity) {
    let mut app = host_app::make_host_app();
    app.insert_resource(test_item_table());
    app.add_plugins((
        GamePauseHostPlugin,
        CommandPlugin::<VanillaCommands>::new(),
        VanillaCommandsPlugin,
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaItemEntityPlugin,
        InventoryPersistencePlugin,
        VanillaDeathDropsPlugin,
        VanillaRespawnPlugin::default(),
    ));
    let mut server = PlayServer::start_in(
        app,
        &[("minecraft:overworld", "minecraft:overworld")],
        &[],
        2,
    );
    queue_stone_column(&server, 0, 0);
    let keep_inventory = i32::from(case.keep_inventory);
    server.at_tick_start(move |world| {
        world
            .resource_mut::<GameRules>()
            .set(GameRule::KeepInventory, keep_inventory);
    });
    let registry = server.app.world().resource::<PersistedRegistry>();
    let snapshot =
        PersistedSnapshot::from_dat(file(case), registry, Path::new("player.dat")).unwrap();
    let arrival = Arrival {
        uuid: Uuid::new_v4(),
        name: "dying",
        position: DVec3::new(8.5, 64.0, 8.5),
        view_distance: 2,
    };
    let anchor = host_app::admit_with_file(&mut server.app, server.dim, &arrival, &snapshot);
    let bystander = Arrival {
        uuid: Uuid::new_v4(),
        name: "bystander",
        position: DVec3::new(13.5, 64.0, 13.5),
        view_distance: 2,
    };
    host_app::admit(&mut server.app, server.dim, &bystander);
    let (_, (player, slots)) =
        server.ticks_to_player(anchor, 3, |world, player| (player, held(world, player)));
    assert_eq!(slots, START, "{}: the file fills the slots", case.name);
    (server, anchor, player)
}

#[test]
fn a_dying_player_drops_what_the_rules_select() {
    for case in &CASES {
        let (mut server, anchor, _) = start(case);
        if let Some(slot) = case.cursor_from {
            pick_up(&mut server, anchor, slot);
        }

        server.queue(
            anchor,
            &ServerboundChatCommand {
                command: Bounded("kill @s"),
            },
        );
        let (_, (dead, slots, drops)) = server.ticks_to_player(anchor, 2, |world, player| {
            let dead = host_app::health_view(world, player)
                .unwrap()
                .death_time
                .is_some();
            (dead, held(world, player), dropped(world))
        });

        assert!(dead, "{}: the player is dead", case.name);
        assert_eq!(
            (slots, drops),
            (case.held.to_vec(), sorted(case.dropped_at_death)),
            "{}: at the death",
            case.name
        );
        if let Some(exit) = case.before_removal {
            assert_eq!(
                leave_death(&mut server, anchor, exit),
                sorted(case.dropped_at_removal),
                "{}: before the removal",
                case.name
            );
        }
        let (_, drops) = server.ticks_to(anchor, 22, dropped);
        assert_eq!(
            drops,
            sorted(case.dropped_at_removal),
            "{}: after the removal",
            case.name
        );
    }
}

#[test]
fn a_player_killed_by_a_command_in_a_pause_drops_its_inventory() {
    let case = &CASES[0];
    let (mut server, anchor, _) = start(case);
    set_host(&mut server, PauseWish::Pause);
    server.ticks(anchor, 2);
    server.queue(
        anchor,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    server.ticks(anchor, 3);
    set_host(&mut server, PauseWish::Run);
    let (_, (dead, slots, drops)) = server.ticks_to_player(anchor, 3, |world, player| {
        let dead = host_app::health_view(world, player)
            .unwrap()
            .death_time
            .is_some();
        (dead, held(world, player), dropped(world))
    });

    assert!(dead, "the player is dead");
    assert_eq!(
        (slots, drops),
        (case.held.to_vec(), sorted(case.dropped_at_death)),
    );
}

#[test]
fn a_double_respawn_or_an_open_menu_drops_each_stack_once() {
    two_respawn_packets_of_one_tick_respawn_once_and_drop_the_cursor_once();
    a_death_closes_the_open_menu_before_the_kill_and_drops_its_cursor_stack();
}

fn two_respawn_packets_of_one_tick_respawn_once_and_drop_the_cursor_once() {
    let case = CASES
        .iter()
        .find(|case| matches!(case.before_removal, Some(Exit::Respawn)))
        .unwrap();
    let (mut server, anchor, _) = start(case);
    pick_up(&mut server, anchor, MENU_SLOT_OF_MAIN_3);
    server.queue(
        anchor,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    let (_, mut cursor) = server.ticks_to(anchor, 2, |world| {
        world
            .resource::<Messages<RespawnRequest>>()
            .get_cursor_current()
    });
    for _ in 0..2 {
        server.queue(
            anchor,
            &ServerboundClientCommand {
                action: ClientCommandAction::PerformRespawn,
            },
        );
    }
    let mut requests = 0;
    let mut respawns = 0;
    let mut drops = Vec::new();
    for _ in 0..2 {
        let (packets, (next, read, lying)) = server.ticks_to(anchor, 1, move |world| {
            let mut cursor = cursor;
            let read = cursor
                .read(world.resource::<Messages<RespawnRequest>>())
                .count();
            (cursor, read, dropped(world))
        });
        cursor = next;
        respawns += packets
            .iter()
            .filter(|packet| matches!(packet, PacketPayload::Respawn(_)))
            .count();
        requests += read;
        drops = lying;
    }
    assert_eq!(
        (requests, respawns, drops),
        (1, 1, sorted(case.dropped_at_removal)),
        "one request and one respawn, and the cursor stack drops once"
    );
}

const MENU_CASES: [Case; 2] = [
    Case {
        name: "PLD-DTH-008: the cursor stack of the closed menu drops with the inventory",
        keep_inventory: false,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: Some(MENU_SLOT_OF_MAIN_3),
        held: &[],
        before_removal: None,
        dropped_at_death: &[STONE, TORCH, HELMET],
        dropped_at_removal: &[STONE, TORCH, HELMET],
    },
    Case {
        name: "PLD-DTH-008: keep_inventory keeps the inventory and drops the whole cursor stack",
        keep_inventory: true,
        game_type: 0,
        helmet_enchantment: None,
        cursor_from: Some(MENU_SLOT_OF_MAIN_3),
        held: &[(HEAD, HELMET), (OFF_HAND, TORCH)],
        before_removal: None,
        dropped_at_death: &[STONE],
        dropped_at_removal: &[STONE],
    },
];

fn open_chest(server: &PlayServer, player: Entity) {
    server.at_tick_start(move |world| {
        let chest = world.spawn(Slots::new(27)).id();
        world.commands().entity(player).open_menu(
            MenuLayout::of(MenuType::Generic9x3).unwrap(),
            MenuParts::new([chest, player]).unwrap(),
            MenuButtons::default(),
        );
    });
}

fn a_death_closes_the_open_menu_before_the_kill_and_drops_its_cursor_stack() {
    for case in &MENU_CASES {
        let (mut server, anchor, player) = start(case);
        if let Some(slot) = case.cursor_from {
            pick_up(&mut server, anchor, slot);
        }
        open_chest(&server, player);
        server.ticks(anchor, 1);

        server.queue(
            anchor,
            &ServerboundChatCommand {
                command: Bounded("kill @s"),
            },
        );
        let (packets, (menus_open, menus_first, slots, drops, in_order)) =
            server.ticks_to_player(anchor, 2, |world, player| {
                let menus = world.get::<Menus>(player).unwrap();
                let (open, first) = (menus.open(), menus.iter().next());
                (
                    open,
                    first,
                    held(world, player),
                    dropped(world),
                    in_id_order(world),
                )
            });

        let order: Vec<&str> = packets
            .iter()
            .filter_map(|packet| match packet {
                PacketPayload::ContainerClose(_) => Some("container_close"),
                PacketPayload::PlayerCombatKill { .. } => Some("player_combat_kill"),
                _ => None,
            })
            .collect();
        assert_eq!(
            order,
            ["container_close", "player_combat_kill"],
            "{}: the packets of the death",
            case.name
        );
        assert_eq!(
            menus_open, menus_first,
            "{}: only the inventory menu stays open",
            case.name
        );
        assert_eq!(
            (slots, drops),
            (case.held.to_vec(), sorted(case.dropped_at_death)),
            "{}: at the death",
            case.name
        );
        assert_eq!(
            in_order, case.dropped_at_death,
            "{}: the network ids follow the order of the drops",
            case.name
        );
        let (_, drops) = server.ticks_to(anchor, 22, dropped);
        assert_eq!(
            drops,
            sorted(case.dropped_at_removal),
            "{}: after the removal",
            case.name
        );
    }
}

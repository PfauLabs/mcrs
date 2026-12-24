use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use mcrs_minecraft_container_click::ClickKind;
use mcrs_minecraft_container_click::EntryPress;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_inventory_menu::EntryPressed;
use mcrs_minecraft_engine_inventory_menu::MenuButtons;
use mcrs_minecraft_engine_inventory_menu::MenuCommandsExt;
use mcrs_minecraft_engine_inventory_menu::MenuOpened;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::MenuTitle;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::PersistedSnapshot;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_menu_key::menu_keys::MenuType;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::Encode;

use crate::server::click::HOTBAR_0;
use crate::server::click::Packet;
use crate::server::click::SESSION;
use crate::server::click::claim;
use crate::server::click::click;
use crate::server::click::joined;
use crate::server::click::sent;
use crate::server::click::summary;
use crate::server::close::close;
use crate::server::fixture::DIRT;
use crate::server::fixture::STONE;
use crate::server::fixture::app;
use crate::server::fixture::apply;
use crate::server::fixture::holders;
use crate::server::fixture::put;
use crate::server::fixture::stacks;

fn open_chest(world: &mut World, player: Entity, chest: Entity, buttons: MenuButtons) {
    let parts = MenuParts::new([chest, player]).expect("two parts");
    world.commands().entity(player).open_menu(
        MenuLayout::of(MenuType::Generic9x3).expect("a generic menu"),
        parts,
        buttons,
    );
    world.flush();
}

#[test]
fn inv_mnu_013_a_click_on_a_button_entry_gives_the_press_of_its_gesture_and_moves_nothing() {
    let cases = [
        (ClickKind::PickUp, 0, Some(EntryPress::Primary)),
        (ClickKind::PickUp, 1, Some(EntryPress::Secondary)),
        (ClickKind::PickUp, 2, None),
        (ClickKind::QuickMove, 0, Some(EntryPress::ShiftPrimary)),
        (ClickKind::QuickMove, 1, Some(EntryPress::ShiftSecondary)),
        (ClickKind::Swap, 8, Some(EntryPress::HotbarKey { slot: 8 })),
        (ClickKind::Swap, 9, None),
        (ClickKind::Swap, 40, Some(EntryPress::OffHandKey)),
        (ClickKind::Throw, 0, Some(EntryPress::DropOneKey)),
        (ClickKind::Throw, 1, Some(EntryPress::DropStackKey)),
        (ClickKind::Clone, 2, Some(EntryPress::PickItem)),
        (ClickKind::PickUpAll, 0, None),
    ];
    for (kind, button, press) in cases {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        let chest = world.spawn(Slots::new(27)).id();
        put(world, chest, 13, STONE, 3);
        open_chest(world, player, chest, MenuButtons::default().with(13));
        sent(world);
        let menu = open_menu(world, player);

        click(
            world,
            player,
            Packet::of(kind, button, 13)
                .in_container(1)
                .claiming(vec![(13, None)], claim(STONE, 3)),
        );
        world.run_schedule(FixedUpdate);

        let name = format!("{kind:?} with the button {button}");
        let expected = press.map(|press| EntryPressed {
            viewer: player,
            menu,
            entry: 13,
            press,
        });
        assert_eq!(presses(world), Vec::from_iter(expected), "{name}");
        assert_eq!(stacks(world, chest), [(13, STONE, 3)], "{name}");
        assert_eq!(stacks(world, player), [(0, STONE, 5)], "{name}");
        assert_eq!(stacks(world, holders(world, player).cursor), [], "{name}");
        assert_eq!(
            sent(world),
            [
                "slot 13 1x3 state 2",
                "cursor empty",
                "slot 45 empty state 2"
            ],
            "{name}"
        );
    }
}

#[test]
fn inv_mnu_015_a_click_on_a_button_entry_in_an_open_drag_only_resets_the_drag() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let cursor = holders(world, player).cursor;
    put(world, cursor, 0, DIRT, 2);
    let chest = world.spawn(Slots::new(27)).id();
    put(world, chest, 13, STONE, 3);
    open_chest(world, player, chest, MenuButtons::default().with(13));
    let menu = open_menu(world, player);

    click(world, player, Packet::drag_start(1).in_container(1));
    let press = || Packet::pick_up(1, 13).in_container(1);
    click(world, player, press());
    assert_eq!(presses(world), []);

    click(world, player, press());
    let pressed = EntryPressed {
        viewer: player,
        menu,
        entry: 13,
        press: EntryPress::Primary,
    };
    assert_eq!(presses(world), [pressed]);
}

#[test]
fn inv_mnu_014_a_drag_over_only_a_button_entry_presses_it() {
    let cases: [(u8, &[u16], Option<EntryPress>, u8); 3] = [
        (0, &[13], Some(EntryPress::Primary), 8),
        (4, &[13], Some(EntryPress::Secondary), 8),
        (0, &[13, 14], None, 4),
    ];
    for (start, entries, press, carried) in cases {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        let cursor = holders(world, player).cursor;
        put(world, cursor, 0, STONE, 8);
        let chest = world.spawn(Slots::new(27)).id();
        put(world, chest, 13, STONE, 3);
        open_chest(world, player, chest, MenuButtons::default().with(13));
        let menu = open_menu(world, player);

        let drag = |button, entry| Packet::of(ClickKind::Drag, button, entry).in_container(1);
        click(world, player, drag(start, 0));
        for &entry in entries {
            click(world, player, drag(start + 1, entry));
        }
        click(world, player, drag(start + 2, 0));

        let name = format!("start {start} over {entries:?}");
        let expected = press.map(|press| EntryPressed {
            viewer: player,
            menu,
            entry: 13,
            press,
        });
        assert_eq!(presses(world), Vec::from_iter(expected), "{name}");
        assert_eq!(stacks(world, cursor), [(0, STONE, carried)], "{name}");
        assert_eq!(stacks(world, chest)[0], (13, STONE, 3), "{name}");
    }
}

#[test]
fn inv_mnu_012_a_key_does_not_take_the_stack_of_a_button_entry_in_the_hotbar() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let chest = world.spawn(Slots::new(27)).id();
    put(world, chest, 1, DIRT, 2);
    open_chest(world, player, chest, MenuButtons::default().with(54));

    for entry in [0, 1] {
        let key = Packet::of(ClickKind::Swap, 0, entry).in_container(1);
        click(world, player, key);
    }

    assert_eq!(presses(world), []);
    assert_eq!(stacks(world, chest), [(1, DIRT, 2)]);
    assert_eq!(stacks(world, player), [(0, STONE, 5)]);
}

#[test]
fn inv_syn_011_the_off_hand_is_corrected_at_once_only_when_the_client_is_wrong() {
    let swapped = || vec![(13, None)];
    let cases = [
        (
            "the client is right",
            1,
            swapped(),
            GameMode::Survival,
            vec![],
        ),
        (
            "the claim is wrong",
            1,
            vec![],
            GameMode::Survival,
            vec!["slot 13 empty state 2", "slot 45 1x3 state 2"],
        ),
        (
            "the state id is old",
            0,
            swapped(),
            GameMode::Survival,
            vec!["content state 2", "slot 45 1x3 state 2"],
        ),
        (
            "a spectator",
            1,
            swapped(),
            GameMode::Spectator,
            vec!["content state 2", "slot 45 empty state 2"],
        ),
    ];
    for (name, state_id, changed, game_mode, expected) in cases {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        world.entity_mut(player).insert(PlayerGameMode(game_mode));
        let chest = world.spawn(Slots::new(27)).id();
        put(world, chest, 13, STONE, 3);
        open_chest(world, player, chest, MenuButtons::default());
        sent(world);

        let key = Packet::of(ClickKind::Swap, 40, 13)
            .in_container(1)
            .with_state(state_id)
            .claiming(changed, None);
        click(world, player, key);
        world.run_schedule(FixedUpdate);
        assert_eq!(sent(world), expected, "{name}");

        close(world, player);
        let closed = if expected.is_empty() {
            vec!["slot 45 1x3 state 2"]
        } else {
            vec![]
        };
        assert_eq!(sent(world), closed, "{name}: after the close");
    }
}

fn open_menu(world: &World, player: Entity) -> Entity {
    world
        .get::<Menus>(player)
        .and_then(Menus::open)
        .expect("the player has an open menu")
}

fn presses(world: &mut World) -> Vec<EntryPressed> {
    world
        .resource_mut::<Messages<EntryPressed>>()
        .drain()
        .collect()
}

#[test]
fn inv_syn_007_a_close_hands_the_shared_client_views_to_the_inventory_menu() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let cursor = holders(world, player).cursor;
    put(world, cursor, 0, STONE, 2);
    world.run_schedule(FixedUpdate);
    assert_eq!(sent(world), ["cursor 1x2"]);
    let chest = world.spawn(Slots::new(27)).id();
    open_chest(world, player, chest, MenuButtons::default());
    assert_eq!(sent(world), ["open 1", "content state 1"]);
    put(world, player, 1, DIRT, 4);
    world.run_schedule(FixedUpdate);
    assert_eq!(sent(world), ["slot 55 2x4 state 2"]);

    close(world, player);

    assert_eq!(stacks(world, player), [(0, STONE, 7), (1, DIRT, 4)]);
    assert_eq!(
        sent(world),
        ["slot 36 1x7 state 2"],
        "P[1] matches the view of the chest, the emptied cursor matches the empty view"
    );

    open_chest(world, player, chest, MenuButtons::default());
    assert_eq!(sent(world), ["open 2", "content state 1"]);
    world.commands().entity(player).close_menu();
    world.flush();
    assert_eq!(sent(world), ["close 2"]);
}

#[test]
fn inv_mnu_009_010_open_screen_carries_the_title_of_the_opener_or_the_empty_text() {
    let cases: [(Option<MenuTitle>, &[u8]); 2] = [
        (
            Some(MenuTitle(Text::text("Shop"))),
            &[0x08, 0x00, 0x04, b'S', b'h', b'o', b'p'],
        ),
        (None, &[0x08, 0x00, 0x00]),
    ];
    for (title, expected) in cases {
        let mut app = app();
        let world = app.world_mut();
        let player = joined(world);
        let chest = world.spawn(Slots::new(27)).id();
        let parts = MenuParts::new([chest, player]).expect("two parts");
        let mut viewer = world.commands();
        let mut viewer = viewer.entity(player);
        match title {
            Some(title) => viewer.open_titled_menu(
                MenuLayout::of(MenuType::Generic9x3).expect("a generic menu"),
                parts,
                MenuButtons::default(),
                title,
            ),
            None => viewer.open_menu(
                MenuLayout::of(MenuType::Generic9x3).expect("a generic menu"),
                parts,
                MenuButtons::default(),
            ),
        };
        world.flush();

        let packets: Vec<OutboundPlayerPacket> = world
            .resource_mut::<Messages<OutboundPlayerPacket>>()
            .drain()
            .collect();
        let mut sent_title = Vec::new();
        let mut sent_type = Vec::new();
        for packet in &packets {
            if let PacketPayload::OpenScreen(screen) = &packet.data {
                screen
                    .menu_type
                    .encode(&mut sent_type)
                    .expect("a menu type encodes");
                screen
                    .title
                    .encode(&mut sent_title)
                    .expect("a title encodes");
            }
        }
        assert_eq!(sent_title, expected);
        assert_eq!(sent_type, [2]);
    }
}

fn screens(world: &mut World) -> Vec<String> {
    let packets: Vec<OutboundPlayerPacket> = world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .drain()
        .collect();
    packets
        .iter()
        .filter_map(|packet| match &packet.data {
            PacketPayload::ContainerClose(close) => Some(format!("close {}", close.container_id.0)),
            PacketPayload::OpenScreen(screen) => Some(format!("open {}", screen.container_id.0)),
            PacketPayload::ContainerSetContent(content) => Some(format!(
                "content {} state {} cursor {}",
                content.container_id.0,
                content.state_seqno.0,
                summary(&content.carried_item)
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn inv_mnu_007_011_a_menu_over_a_chest_closes_it_first_and_one_over_the_inventory_keeps_the_cursor()
{
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let cursor = holders(world, player).cursor;
    put(world, cursor, 0, STONE, 2);
    world.run_schedule(FixedUpdate);
    assert_eq!(sent(world), ["cursor 1x2"]);
    let chest = world.spawn(Slots::new(27)).id();

    open_chest(world, player, chest, MenuButtons::default());
    assert_eq!(
        screens(world),
        ["open 1", "content 1 state 1 cursor 1x2"],
        "over the inventory menu the cursor stack stays on the cursor"
    );

    open_chest(world, player, chest, MenuButtons::default());
    assert_eq!(
        screens(world),
        ["close 1", "open 2", "content 2 state 1 cursor empty"],
        "the close of the chest empties the cursor before the new menu exists"
    );
    assert_eq!(stacks(world, player), [(0, STONE, 7)]);
}

#[test]
fn itx_jav_014_a_drag_open_in_the_previous_menu_does_not_reach_the_new_menu() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let chest = world.spawn(Slots::new(27)).id();
    put(world, chest, 13, STONE, 3);
    click(
        world,
        player,
        Packet::pick_up(1, HOTBAR_0).claiming(vec![(HOTBAR_0, None)], claim(STONE, 5)),
    );
    click(
        world,
        player,
        Packet::drag_start(1).claiming(vec![], claim(STONE, 5)),
    );
    world.run_schedule(FixedUpdate);
    open_chest(world, player, chest, MenuButtons::default());
    let _ = sent(world);

    click(
        world,
        player,
        Packet::pick_up(1, 13)
            .in_container(1)
            .claiming(vec![(13, claim(STONE, 8))], None),
    );
    world.run_schedule(FixedUpdate);

    assert_eq!(stacks(world, chest), [(13, STONE, 8)]);
    assert_eq!(stacks(world, holders(world, player).cursor), []);
}

#[test]
fn itx_jav_014_a_drag_open_under_a_closed_menu_does_not_reach_the_menu_below() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    let chest = world.spawn(Slots::new(27)).id();
    click(
        world,
        player,
        Packet::pick_up(1, HOTBAR_0).claiming(vec![(HOTBAR_0, None)], claim(STONE, 5)),
    );
    click(
        world,
        player,
        Packet::drag_start(1).claiming(vec![], claim(STONE, 5)),
    );
    world.run_schedule(FixedUpdate);
    open_chest(world, player, chest, MenuButtons::default());
    world.commands().entity(player).close_menu();
    world.flush();
    world.run_schedule(FixedUpdate);
    let _ = sent(world);

    click(
        world,
        player,
        Packet::pick_up(1, HOTBAR_0).claiming(vec![(HOTBAR_0, None)], claim(STONE, 5)),
    );
    world.run_schedule(FixedUpdate);

    assert_eq!(stacks(world, player), []);
    assert_eq!(
        stacks(world, holders(world, player).cursor),
        [(0, STONE, 5)]
    );
}

#[derive(Resource, Default)]
struct Opened(Vec<Entity>);

#[test]
fn pld_dev_007_a_dead_player_gets_its_inventory_menu_and_no_other_menu() {
    let mut app = app();
    app.init_resource::<Opened>().add_observer(
        |opened: On<MenuOpened>, mut seen: ResMut<Opened>| {
            seen.0.push(opened.menu);
        },
    );
    let world = app.world_mut();
    let player = world.spawn((Player, Owner(SESSION))).id();
    spawn_health(world.commands().entity(player), InitialHealth::new(0.0));
    world.flush();
    apply(world, player, &PersistedSnapshot::new());
    world.run_schedule(FixedUpdate);
    assert_eq!(
        screens(world),
        ["content 0 state 1 cursor empty"],
        "the inventory menu of a dead player is synced"
    );
    let cursor = holders(world, player).cursor;
    put(world, cursor, 0, STONE, 2);
    world.run_schedule(FixedUpdate);
    sent(world);
    let chest = world.spawn(Slots::new(27)).id();

    open_chest(world, player, chest, MenuButtons::default());
    world.run_schedule(FixedUpdate);

    assert_eq!(screens(world), Vec::<String>::new());
    let menus = world.get::<Menus>(player).expect("the player has menus");
    assert_eq!(menus.iter().count(), 1);
    assert_eq!(menus.open(), menus.iter().next());
    let first = menus.iter().next();
    let opened = &world.resource::<Opened>().0;
    assert!(
        opened.iter().all(|menu| Some(*menu) == first),
        "no menu other than the inventory menu opens for a dead player"
    );
    assert_eq!(stacks(world, cursor), [(0, STONE, 2)]);
    assert_eq!(stacks(world, player), []);
}

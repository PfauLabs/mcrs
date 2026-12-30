use bevy::prelude::*;
use mcrs_minecraft_client_local_server::test_support;
use mcrs_minecraft_container_click::EntryPress;
use mcrs_minecraft_engine_inventory_menu::{EntryPressed, MenuButtons, MenuOpened, MenuParts};
use mcrs_minecraft_engine_item::{ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders, DimensionSeed, NotInSeed};
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_table::ItemTable;

use super::container_menus::{menu_stacks, open_chest, open_chest_on_command, server_stack};
use super::screen_clicks::{CONTROL, Event, LEFT, MIDDLE, Pointer, RIGHT, SHIFT, add_input, play};
use crate::local_world::LocalWorld;
use crate::stacks::{Item, Stack, cursor, stack_at};

const BUTTON: u16 = 1;

const OFF_HAND: u16 = 40;

const ANSWER: Stack = Stack {
    item: Item::Dirt,
    count: 1,
};

const OVER_BUTTON: Event = Event::Move(Pointer::ChestEntry(BUTTON));

const CASES: &[(&[Event], EntryPress)] = &[
    (&[Event::Press(LEFT)], EntryPress::Primary),
    (&[Event::Press(RIGHT)], EntryPress::Secondary),
    (
        &[Event::Key(SHIFT), Event::Press(LEFT)],
        EntryPress::ShiftPrimary,
    ),
    (
        &[Event::Key(SHIFT), Event::Press(RIGHT)],
        EntryPress::ShiftSecondary,
    ),
    (
        &[Event::Key(KeyCode::Digit1)],
        EntryPress::HotbarKey { slot: 0 },
    ),
    (
        &[Event::Key(KeyCode::Digit9)],
        EntryPress::HotbarKey { slot: 8 },
    ),
    (&[Event::Key(KeyCode::KeyF)], EntryPress::OffHandKey),
    (&[Event::Key(KeyCode::KeyQ)], EntryPress::DropOneKey),
    (
        &[Event::Key(CONTROL), Event::Key(KeyCode::KeyQ)],
        EntryPress::DropStackKey,
    ),
    (&[Event::Press(MIDDLE)], EntryPress::PickItem),
];

#[test]
fn inv_mnu_013_each_gesture_of_the_client_on_a_button_entry_presses_it_and_the_icon_returns() {
    let mut world = LocalWorld::join("button-presses", serve_button_menu, add_input);
    let viewer = world.viewer;
    let menu = open_chest(&mut world.app, viewer, 1);
    let mut expected = menu_stacks(world.app.world(), menu);
    assert!(expected[usize::from(BUTTON)].is_some(), "the button icon");

    for &(gesture, press) in CASES {
        play(&mut world.app, &[OVER_BUTTON]);
        play(&mut world.app, gesture);
        let lift: Vec<Event> = gesture
            .iter()
            .filter_map(|&event| match event {
                Event::Press(button) => Some(Event::Release(button)),
                Event::Key(key) => Some(Event::Lift(key)),
                _ => None,
            })
            .collect();
        play(&mut world.app, &lift);
        test_support::round_trip(&mut world.app).unwrap();

        expected[usize::from(answer_entry(press))] = Some(ANSWER);
        assert_eq!(
            menu_stacks(world.app.world(), menu),
            expected,
            "{press:?}: the entries of the menu"
        );
        assert_eq!(
            cursor(world.app.world(), viewer),
            None,
            "{press:?}: the cursor"
        );
        assert_eq!(
            stack_at(world.app.world(), viewer, OFF_HAND),
            None,
            "{press:?}: the off hand"
        );
    }
    world.leave();
}

fn answer_entry(press: EntryPress) -> u16 {
    match press {
        EntryPress::Primary => 9,
        EntryPress::Secondary => 10,
        EntryPress::ShiftPrimary => 11,
        EntryPress::ShiftSecondary => 12,
        EntryPress::OffHandKey => 13,
        EntryPress::DropOneKey => 14,
        EntryPress::DropStackKey => 15,
        EntryPress::PickItem => 16,
        EntryPress::HotbarKey { slot } => 18 + u16::from(slot),
    }
}

fn serve_button_menu(server: &mut App) {
    open_chest_on_command(server);
    server
        .world_mut()
        .get_resource_or_init::<DimensionBuilders>()
        .add(add_button_menu);
}

fn add_button_menu(
    _: &DimensionSeed,
    _: &DimensionBuild<'_>,
    dimension: &mut SubApp,
) -> Result<(), NotInSeed> {
    dimension
        .add_observer(declare_button)
        .add_systems(FixedUpdate, answer_presses);
    Ok(())
}

fn declare_button(
    opened: On<MenuOpened>,
    layouts: Query<&MenuLayout>,
    mut buttons: Query<&mut MenuButtons>,
) {
    if layouts.get(opened.menu) == Ok(&MenuLayout::INVENTORY) {
        return;
    }
    *buttons.get_mut(opened.menu).unwrap() = MenuButtons::default().with(BUTTON);
}

fn answer_presses(
    mut pressed: MessageReader<EntryPressed>,
    menus: Query<&MenuParts>,
    items: Res<ItemTable>,
    mut commands: Commands,
) {
    for press in pressed.read() {
        assert_eq!(press.entry, BUTTON);
        let chest = menus
            .get(press.menu)
            .unwrap()
            .holder(MenuLayout::GENERIC_CONTAINER)
            .unwrap();
        commands
            .spawn_stack(server_stack(&items, ANSWER))
            .put_at(chest, answer_entry(press.press));
    }
}

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::RunSystemOnce;
use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_container_click::ClickKind;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_engine_inventory_click::MenuClick;
use mcrs_minecraft_engine_inventory_click::MenuClickError;
use mcrs_minecraft_engine_inventory_click::MenuClickPlugin;
use mcrs_minecraft_engine_inventory_click::MenuClicker;
use mcrs_minecraft_engine_inventory_click::MenuClicks;
use mcrs_minecraft_engine_inventory_menu::MenuButtons;
use mcrs_minecraft_engine_inventory_menu::MenuCommandsExt;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::MenuPlugin;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_item_request::RequestSourceAppExt;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_click::ClickError;
use mcrs_minecraft_inventory_click::ClickPlayer;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_inventory_player::Holder;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;

fn table(components: &[&str]) -> ItemTable {
    let sources: Vec<String> = (0u16..)
        .zip(components)
        .map(|(id, components)| {
            format!(
                r#"{{"format_version": "1.21.130", "minecraft:item": {{"description": {{"identifier": "minecraft:item_{id}", "protocol_id": {id}}}, "components": {components}}}}}"#
            )
        })
        .collect();
    let names = report_names().expect("the report names load");
    bake(
        sources.iter().map(|source| DefinitionFile {
            name: "test",
            bytes: source.as_bytes(),
        }),
        names,
    )
    .expect("the test items bake")
    .table
}

fn drag(button: u8, clicked: Clicked) -> Click {
    Click {
        kind: ClickKind::Drag,
        button,
        clicked,
    }
}

struct Fixture {
    app: App,
    viewer: Entity,
    clicker: MenuClicker,
    id: RequestId,
}

pub(crate) fn request(planned: MenuClick<'_>, id: RequestId) -> Request {
    match planned {
        MenuClick::Operations(operations) => operations.request(id),
        MenuClick::Press(pressed) => panic!("a menu without buttons: {pressed:?}"),
    }
}

fn open_inventory(carried: u8, held: &[(u16, u8)]) -> Fixture {
    let mut app = App::new();
    let table = table(&[r#"{"minecraft:max_stack_size": 64}"#]);
    app.insert_resource(table)
        .add_plugins((ItemPlugin, MenuPlugin, MenuClickPlugin));
    let source = app.allocate_request_source().unwrap();
    let world = app.world_mut();
    let viewer = world
        .spawn(Slots::new(usize::from(Holder::Inventory.slot_count())))
        .id();
    let craft_grid = world.spawn(Slots::new(4)).id();
    let craft_result = world.spawn(Slots::new(1)).id();
    let cursor = world.spawn(Slots::new(1)).id();
    let parts = MenuParts::new([viewer, craft_grid, craft_result]).unwrap();
    let mut commands = world.commands();
    let stack = |count| ItemStack::new(Kind(0), Count::new(count).unwrap());
    commands.spawn_stack(stack(carried)).put_at(cursor, 0);
    for &(index, count) in held {
        commands.spawn_stack(stack(count)).put_at(viewer, index);
    }
    commands
        .entity(viewer)
        .open_menu(MenuLayout::INVENTORY, parts, MenuButtons::default());
    world.flush();
    let clicker = MenuClicker {
        player: ClickPlayer::default(),
        cursor: SlotRef {
            holder: cursor,
            index: 0,
        },
    };
    Fixture {
        app,
        viewer,
        clicker,
        id: RequestId { source, serial: 1 },
    }
}

#[test]
fn two_drag_clicks_in_one_system_see_each_other() {
    let Fixture {
        mut app,
        viewer,
        clicker,
        id,
    } = open_inventory(8, &[]);

    let ends = app
        .world_mut()
        .run_system_once(move |mut clicks: MenuClicks| {
            [
                drag(0, Clicked::Outside),
                drag(1, Clicked::Entry(36)),
                drag(1, Clicked::Entry(37)),
                drag(2, Clicked::Outside),
            ]
            .map(|click| {
                let planned = clicks.plan(viewer, click, clicker, None).unwrap();
                request(planned, id).ops().count()
            })
        })
        .unwrap();

    assert_eq!(ends, [0, 0, 0, 2]);
}

fn split_ops(request: &Request) -> Vec<(SlotRef, SlotRef, u8)> {
    request
        .ops()
        .map(|op| match op {
            Op::Split { from, to, count } => (from, to, count),
            other => panic!("unexpected op: {other:?}"),
        })
        .collect()
}

#[test]
fn a_click_uses_only_the_shown_entries() {
    let Fixture {
        mut app,
        viewer,
        clicker,
        id,
    } = open_inventory(6, &[(9, 63), (0, 5)]);

    let hidden = Err(MenuClickError::Click(ClickError::NoSuchEntry));
    let (pick_up_ops, drag_ops, quick_move_ops) = app
        .world_mut()
        .run_system_once(move |mut clicks: MenuClicks| {
            let mut plan = |click, shown| {
                clicks
                    .plan(viewer, click, clicker, shown)
                    .map(|planned| split_ops(&request(planned, id)))
            };
            let hotbar = Some(36..45);
            let on = |kind, entry| Click {
                kind,
                button: 0,
                clicked: Clicked::Entry(entry),
            };
            for kind in [ClickKind::PickUp, ClickKind::QuickMove] {
                assert_eq!(plan(on(kind, 9), hotbar.clone()), hidden, "{kind:?}");
            }
            let quick_move = plan(on(ClickKind::QuickMove, 36), hotbar.clone());
            let pick_up = plan(on(ClickKind::PickUpAll, 37), hotbar.clone());

            for click in [drag(0, Clicked::Outside), drag(1, Clicked::Entry(10))] {
                assert_eq!(plan(click, None), Ok(Vec::new()));
            }
            assert_eq!(plan(drag(2, Clicked::Outside), hotbar.clone()), hidden);

            assert_eq!(
                plan(drag(0, Clicked::Outside), hotbar.clone()),
                Ok(Vec::new())
            );
            assert_eq!(plan(drag(1, Clicked::Entry(10)), hotbar.clone()), hidden);
            for entry in [37, 38] {
                let joined = plan(drag(1, Clicked::Entry(entry)), hotbar.clone());
                assert_eq!(joined, Ok(Vec::new()));
            }
            (pick_up, plan(drag(2, Clicked::Outside), hotbar), quick_move)
        })
        .unwrap();

    let slot = |index| SlotRef {
        holder: viewer,
        index,
    };
    let cursor = clicker.cursor;
    assert_eq!(quick_move_ops, Ok(Vec::new()));
    assert_eq!(pick_up_ops, Ok(vec![(slot(0), cursor, 5)]));
    assert_eq!(
        drag_ops,
        Ok(vec![(cursor, slot(1), 3), (cursor, slot(2), 3)])
    );
}

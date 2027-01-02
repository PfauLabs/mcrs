use bevy_app::Update;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_inventory_menu::CloseOrigin;
use mcrs_minecraft_engine_inventory_menu::MenuClosed;
use mcrs_minecraft_engine_inventory_menu::MenuOpenCheck;
use mcrs_minecraft_engine_inventory_menu::MenuOpened;
use mcrs_minecraft_engine_slots::Slots;

use crate::fixture::Logged;
use crate::fixture::app;
use crate::fixture::close;
use crate::fixture::log;
use crate::fixture::menus;
use crate::fixture::open;

fn opened(viewer: Entity, menu: Entity) -> Logged {
    Logged::Opened(MenuOpened { viewer, menu })
}

fn closed(viewer: Entity, menu: Entity) -> Logged {
    Logged::Closed(MenuClosed {
        viewer,
        menu,
        origin: CloseOrigin::Game,
    })
}

#[test]
fn a_second_open_closes_the_menu_above_the_first() {
    let mut app = app();
    let viewer = app.world_mut().spawn_empty().id();
    let first = open(&mut app, viewer, &[]);
    let above = open(&mut app, viewer, &[]);
    let next = open(&mut app, viewer, &[]);

    assert_eq!(
        log(&app),
        [
            opened(viewer, first),
            opened(viewer, above),
            closed(viewer, above),
            opened(viewer, next),
        ]
    );
    assert_eq!(menus(&app, viewer), [first, next]);
    assert!(app.world().get_entity(above).is_err());
}

#[test]
fn close_despawns_the_menu_above_the_first_and_keeps_the_first() {
    let mut app = app();
    let viewer = app.world_mut().spawn_empty().id();
    let first = open(&mut app, viewer, &[]);
    let above = open(&mut app, viewer, &[]);
    close(&mut app, viewer);
    close(&mut app, viewer);

    assert_eq!(
        log(&app),
        [
            opened(viewer, first),
            opened(viewer, above),
            closed(viewer, above),
            closed(viewer, first),
        ]
    );
    assert_eq!(menus(&app, viewer), [first]);
    assert!(app.world().get_entity(above).is_err());
}

#[test]
fn a_refused_check_opens_no_menu_above_the_first() {
    let mut app = app();
    app.add_observer(|mut check: On<MenuOpenCheck>| check.refuse());
    let viewer = app.world_mut().spawn_empty().id();
    let first = open(&mut app, viewer, &[]);
    open(&mut app, viewer, &[]);

    assert_eq!(log(&app), [opened(viewer, first)]);
    assert_eq!(menus(&app, viewer), [first]);
}

#[derive(Resource)]
struct Doomed(Entity);

#[test]
fn a_despawned_part_holder_closes_the_open_menu_in_the_same_update() {
    let mut app = app();
    let holder = app.world_mut().spawn(Slots::new(3)).id();
    let viewer = app.world_mut().spawn(Slots::new(3)).id();
    let first = open(&mut app, viewer, &[viewer, holder]);
    let above = open(&mut app, viewer, &[viewer, holder]);
    app.insert_resource(Doomed(holder)).add_systems(
        Update,
        |doomed: Res<Doomed>, mut commands: Commands| {
            commands.entity(doomed.0).try_despawn();
        },
    );
    app.update();

    assert_eq!(log(&app).last(), Some(&closed(viewer, above)));
    assert_eq!(menus(&app, viewer), [first]);
    assert!(app.world().get_entity(above).is_err());
}

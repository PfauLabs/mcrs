use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_health::{
    Dying, Health, HealthRequest, HealthWrite, HurtTimers, InitialHealth,
};

use crate::scene;

fn counters(app: &bevy_app::App, entity: Entity) -> (u8, u8, Option<u8>) {
    let world = app.world();
    let timers = world
        .get::<HurtTimers>(entity)
        .expect("a living entity")
        .state();
    let dying = world
        .get::<Dying>(entity)
        .map(|dying| dying.state().death_time);
    (timers.hurt_time, timers.damage_cooldown, dying)
}

#[test]
fn a_spawn_with_a_running_timer_or_a_death_time_enters_the_work_list() {
    let mut app = scene::app();
    let hurt = scene::living(&mut app, 10.0);
    let dead = scene::living(&mut app, 10.0);
    scene::with_initial_health(
        &mut app,
        hurt,
        InitialHealth {
            hurt_time: 3,
            ..InitialHealth::new(10.0)
        },
    );
    scene::with_initial_health(
        &mut app,
        dead,
        InitialHealth {
            death_time: 5,
            ..InitialHealth::new(0.0)
        },
    );
    scene::tick(&mut app);
    assert_eq!(
        [counters(&app, hurt), counters(&app, dead)],
        [(2, 0, None), (0, 0, Some(6))],
        "the first tick after the spawn counts each initial timer once"
    );
}

#[test]
fn the_requests_of_one_target_in_one_run_end_in_one_dying_state() {
    for (case, health, writes, expected) in [
        (
            "set to zero then reset",
            10.0,
            [
                HealthWrite::Set { health: 0.0 },
                HealthWrite::Reset { max_health: 20.0 },
            ],
            (Some(20.0), false),
        ),
        (
            "reset then set to zero on a dying target",
            0.0,
            [
                HealthWrite::Reset { max_health: 20.0 },
                HealthWrite::Set { health: 0.0 },
            ],
            (Some(0.0), true),
        ),
    ] {
        let mut app = scene::app();
        let entity = scene::living(&mut app, health);
        for write in writes {
            app.world_mut().write_message(HealthRequest {
                target: entity,
                write,
            });
        }
        scene::tick(&mut app);
        let seen = (
            scene::health(&app, entity),
            app.world().get::<Dying>(entity).is_some(),
        );
        assert_eq!(seen, expected, "{case}");
    }
}

#[test]
fn a_spawn_with_health_ends_the_dying_state_of_an_earlier_spawn() {
    let mut app = scene::app();
    let entity = scene::living(&mut app, 0.0);
    scene::with_health(&mut app, entity, 10.0);
    assert!(
        !app.world().entity(entity).contains::<Dying>(),
        "the dying state follows the health of the latest spawn"
    );
}

#[test]
fn a_reset_and_a_lethal_set_in_one_batch_start_a_fresh_death() {
    let mut app = scene::app();
    let entity = scene::living(&mut app, 10.0);
    scene::with_initial_health(
        &mut app,
        entity,
        InitialHealth {
            death_time: 5,
            ..InitialHealth::new(0.0)
        },
    );
    let world = app.world_mut();
    world.write_message(HealthRequest::reset(entity, 20.0));
    world.write_message(HealthRequest::set(entity, 0.0));
    scene::tick(&mut app);
    assert_eq!(
        counters(&app, entity),
        (0, 0, Some(1)),
        "the reset drops the old death time, and the new death counts its first tick"
    );
}

#[test]
fn set_absorption_updates_absorption_and_reset_clears_it() {
    let mut app = scene::app();
    let entity = scene::living(&mut app, 20.0);
    app.world_mut()
        .write_message(HealthRequest::set_absorption(entity, 4.0));
    scene::tick(&mut app);
    let state = app.world().get::<Health>(entity).unwrap().state();
    assert_eq!((state.health, state.absorption), (20.0, 4.0));
    app.world_mut()
        .write_message(HealthRequest::reset(entity, 20.0));
    scene::tick(&mut app);
    let state = app.world().get::<Health>(entity).unwrap().state();
    assert_eq!((state.health, state.absorption), (20.0, 0.0));
}

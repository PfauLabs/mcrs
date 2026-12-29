use bevy_app::{FixedMain, FixedUpdate};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::DVec3;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{
    Died, Dying, Health, HealthRequestPlugin, HitRecord, HurtTimers,
};
use mcrs_minecraft_engine_tick::{
    CommandSettle, GamePause, GameTickSystems, PaceEdit, TickPace, game_tick_runs,
};
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};
use mcrs_minecraft_motion_state::Transform;

use crate::scene;
use crate::scene::ANY_DAMAGE;
use crate::scene::Executor;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_resource_id::Id;

const OTHER_DAMAGE: Id<DamageType> = Id::checked(1, 64).expect("an id");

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
fn a_lethal_hit_dies_once_and_the_counters_run_down_on_the_hit_mob_only() {
    let mut app = scene::app(Executor::Single);
    let doomed = scene::living(&mut app, 1, 10.0);
    let idle = scene::living(&mut app, 2, 10.0);
    let idle_changed = |app: &bevy_app::App| {
        let entity = app.world().entity(idle);
        [
            entity.get_change_ticks::<Health>(),
            entity.get_change_ticks::<HurtTimers>(),
        ]
        .map(|ticks| ticks.expect("a living entity").changed)
    };
    let idle_before = idle_changed(&app);
    scene::push(
        &mut app,
        scene::request(
            doomed,
            100.0,
            ANY_DAMAGE,
            WriterKey::Command { sequence: 0 },
        ),
    );
    for _ in 0..6 {
        scene::tick(&mut app);
    }
    let deaths: Vec<_> = app
        .world()
        .resource::<Messages<Died>>()
        .iter_current_update_messages()
        .map(|died| died.target)
        .collect();
    assert_eq!(deaths, [doomed], "one death for one lethal hit");
    assert_eq!(
        counters(&app, doomed),
        (4, 14, Some(6)),
        "the hit tick and five ticks after it count down"
    );
    assert_eq!(
        idle_changed(&app),
        idle_before,
        "an untouched mob is never written"
    );
}

#[test]
fn the_client_plugins_beside_the_damage_plugin_count_once_per_tick_until_the_death_ends() {
    let mut app = scene::app_after(Executor::Single, HealthRequestPlugin);
    let doomed = scene::living(&mut app, 1, 10.0);
    scene::push(
        &mut app,
        scene::request(
            doomed,
            100.0,
            ANY_DAMAGE,
            WriterKey::Command { sequence: 0 },
        ),
    );
    for (ticks, expected) in [(12, (0, 8, Some(12))), (13, (0, 0, Some(25)))] {
        for _ in 0..ticks {
            app.world_mut().run_schedule(FixedMain);
        }
        assert_eq!(counters(&app, doomed), expected, "after {ticks} more ticks");
    }
}

#[derive(Clone, Copy, Debug)]
enum Halt {
    Frozen,
    Paused,
}

#[test]
fn a_frozen_tick_counts_only_a_player_and_a_paused_game_counts_no_one() {
    for (halt, player_counters) in [
        (Halt::Frozen, (7, 17, Some(3))),
        (Halt::Paused, (10, 20, Some(0))),
    ] {
        let mut app = scene::app(Executor::Single);
        app.configure_sets(FixedUpdate, GameTickSystems.run_if(game_tick_runs));
        match halt {
            Halt::Frozen => {
                let mut pace = TickPace::new(20);
                pace.edit(PaceEdit::Freeze);
                pace.begin_tick();
                app.insert_resource(pace.state());
            }
            Halt::Paused => {
                app.insert_resource(GamePause::Paused);
            }
        }
        let mob = scene::living(&mut app, 1, 10.0);
        let player = app
            .world_mut()
            .spawn((Player, EntityUuid::from_u128(2), Transform::default()))
            .id();
        scene::with_health(&mut app, player, 10.0);
        let writer = WriterKey::Command { sequence: 0 };
        for target in [mob, player] {
            scene::push(&mut app, scene::request(target, 100.0, ANY_DAMAGE, writer));
        }
        for _ in 0..3 {
            scene::tick(&mut app);
        }
        assert_eq!(
            [counters(&app, mob), counters(&app, player)],
            [(10, 20, Some(0)), player_counters],
            "{halt:?}: a mob never counts, a player counts only in a frozen tick"
        );
    }
}

#[test]
fn an_entity_without_motion_state_takes_hits_and_dies_at_the_position_of_the_hit_entry() {
    let mut app = scene::app(Executor::Single);
    let transform = Transform::from_translation(DVec3::new(3.5, 70.0, -2.5));
    let player = app
        .world_mut()
        .spawn((EntityUuid::from_u128(7), transform))
        .id();
    scene::with_health(&mut app, player, 20.0);
    let writer = WriterKey::Command { sequence: 0 };
    scene::push(&mut app, scene::request(player, 4.0, ANY_DAMAGE, writer));
    scene::tick(&mut app);
    assert_eq!(
        scene::health(&app, player),
        Some(16.0),
        "a hit of 4 lowers 20 health to 16"
    );
    for _ in 0..10 {
        scene::tick(&mut app);
    }
    let entry = DVec3::new(-8.5, 71.0, 12.5);
    scene::push(
        &mut app,
        scene::Request {
            position: Some(entry),
            ..scene::request(player, 100.0, ANY_DAMAGE, writer)
        },
    );
    scene::tick(&mut app);
    let deaths: Vec<_> = app
        .world()
        .resource::<Messages<Died>>()
        .iter_current_update_messages()
        .map(|died| (died.target, died.position))
        .collect();
    assert_eq!(
        deaths,
        [(player, entry)],
        "a lethal hit reports the death at the position of its entry, not at the transform"
    );
}

#[test]
fn only_a_death_sets_the_dying_pose_and_a_spawn_at_no_health_is_still_removed() {
    for (case, health, hits, deaths, died) in [
        ("spawned at no health", 0.0, 0, 0, false),
        ("killed by a hit", 10.0, 1, 1, true),
    ] {
        let mut app = scene::app(Executor::Single);
        let entity = scene::living(&mut app, 1, health);
        let writer = WriterKey::Command { sequence: 0 };
        scene::push(&mut app, scene::request(entity, 100.0, ANY_DAMAGE, writer));
        for _ in 0..20 {
            scene::tick(&mut app);
        }
        let died_count = app
            .world()
            .resource::<Messages<Died>>()
            .iter_current_update_messages()
            .count();
        let dying = app
            .world()
            .get::<Dying>(entity)
            .map(|dying| (dying.died(), dying.state().death_time));
        assert_eq!(
            (scene::damaged(&app).len(), died_count, dying),
            (hits, deaths, Some((died, 20))),
            "{case}"
        );
    }
}

#[test]
fn the_settle_of_a_command_applies_the_hits_of_commands_and_keeps_the_others() {
    let mut app = scene::app(Executor::Single);
    let struck = scene::living(&mut app, 1, 10.0);
    let commanded = scene::living(&mut app, 2, 10.0);
    let attacker = WriterKey::Entity {
        key: EntityUuid::from_u128(3),
    };
    scene::push(&mut app, scene::request(struck, 1.0, ANY_DAMAGE, attacker));
    scene::push_command(
        &mut app,
        scene::request(
            commanded,
            1.0,
            ANY_DAMAGE,
            WriterKey::Command { sequence: 0 },
        ),
    );
    app.world_mut().run_schedule(CommandSettle);
    let settled: Vec<_> = scene::damaged(&app)
        .iter()
        .map(|damaged| damaged.target)
        .collect();
    let waiting: Vec<_> = app
        .world()
        .resource::<PendingHits>()
        .requests()
        .iter()
        .map(|request| request.target.entity)
        .collect();
    scene::tick(&mut app);
    assert_eq!(
        (
            settled,
            waiting,
            scene::health(&app, struck),
            scene::health(&app, commanded)
        ),
        (vec![commanded], vec![struck], Some(9.0), Some(9.0)),
        "the settle applies only the hit of the command, and the tick applies the other hit"
    );
}

#[test]
fn an_entity_queued_again_while_it_counts_counts_once_per_tick() {
    let mut app = scene::app(Executor::Single);
    let first = scene::living(&mut app, 1, 10.0);
    let second = scene::living(&mut app, 2, 10.0);
    let command = WriterKey::Command { sequence: 0 };
    scene::push(&mut app, scene::request(second, 1.0, ANY_DAMAGE, command));
    for _ in 0..3 {
        scene::tick(&mut app);
    }
    scene::push(&mut app, scene::request(first, 1.0, ANY_DAMAGE, command));
    scene::push(&mut app, scene::request(second, 2.0, ANY_DAMAGE, command));
    for _ in 0..3 {
        scene::tick(&mut app);
    }
    assert_eq!(
        (counters(&app, first), counters(&app, second)),
        ((7, 17, None), (4, 14, None)),
        "a second hit inside the cooldown keeps one decrement for each tick"
    );
}

#[test]
fn a_hit_that_the_cooldown_rejects_strikes_and_keeps_the_last_accepted_hit() {
    let mut app = scene::app(Executor::Single);
    let mob = scene::living(&mut app, 1, 10.0);
    for (sequence, damage_type) in [(0, ANY_DAMAGE), (1, OTHER_DAMAGE)] {
        scene::push(
            &mut app,
            scene::request(mob, 1.0, damage_type, WriterKey::Command { sequence }),
        );
        scene::tick(&mut app);
    }
    let record = *app
        .world()
        .get::<HitRecord>(mob)
        .expect("a living entity")
        .state();
    assert_eq!(
        (record.strikes(), record.last().map(|hit| hit.damage_type)),
        (2, Some(ANY_DAMAGE))
    );
}

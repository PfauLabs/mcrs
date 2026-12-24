use bevy_app::FixedUpdate;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_damage::{DamageSource, Hit, HitOutcome};
use mcrs_minecraft_damage::{HealthState, HurtTimersState};
use mcrs_minecraft_engine_damage::{DamageRequest, DamageSet, Health, HurtTimers, PendingHits};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;

use crate::scene;
use crate::scene::Executor;

const SMALL: u32 = 3;
const LARGE: u32 = 4;
const FIRST_COMMAND: u32 = 5;
const SECOND_COMMAND: u32 = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    target: EntityUuid,
    damage_type: u32,
    outcome: HitOutcome,
    health: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Forward,
    Reverse,
}

type HealthAndTimers = (HealthState, HurtTimersState);

fn run(order: Order, executor: Executor) -> (Vec<(EntityUuid, HealthAndTimers)>, Vec<Seen>) {
    let mut app = scene::app(executor);
    let mut spawn = [(9, 20.0), (5, 20.0)];
    if order == Order::Reverse {
        spawn.reverse();
    }
    let targets: Vec<_> = spawn
        .into_iter()
        .map(|(uuid, health)| scene::living(&mut app, uuid, health))
        .collect();
    let by_uuid = |uuid: u128| {
        targets
            .iter()
            .copied()
            .find(|&entity| scene::uuid(&app, entity) == EntityUuid::from_u128(uuid))
            .expect("the target is spawned")
    };
    let [struck, commanded] = [5, 9].map(by_uuid);
    let entity = |key: u128| WriterKey::Entity {
        key: EntityUuid::from_u128(key),
    };
    let command = WriterKey::Command { sequence: 0 };
    let struck_hits = [
        scene::request(struck, 6.0, LARGE, entity(20)),
        scene::request(struck, 2.0, SMALL, entity(3)),
    ];
    let command_hits = [
        scene::request(commanded, 1.0, FIRST_COMMAND, command),
        scene::request(commanded, 5.0, SECOND_COMMAND, command),
    ];
    let requests: Vec<_> = match order {
        Order::Forward => struck_hits.into_iter().chain(command_hits).collect(),
        Order::Reverse => command_hits
            .into_iter()
            .chain(struck_hits.into_iter().rev())
            .collect(),
    };
    for request in requests {
        scene::push_in_pass(&mut app, request);
    }
    scene::tick(&mut app);
    let mut states: Vec<(EntityUuid, HealthAndTimers)> = targets
        .iter()
        .map(|&entity| {
            let world = app.world();
            let health = world.get::<Health>(entity).expect("a living entity");
            let timers = world.get::<HurtTimers>(entity).expect("a living entity");
            (
                scene::uuid(&app, entity),
                (*health.state(), *timers.state()),
            )
        })
        .collect();
    states.sort_by_key(|(uuid, _)| *uuid);
    let seen = scene::damaged(&app)
        .into_iter()
        .map(|damaged| Seen {
            target: scene::uuid(&app, damaged.target),
            damage_type: damaged.source.damage_type,
            outcome: damaged.report.outcome,
            health: damaged.report.health,
        })
        .collect();
    (states, seen)
}

#[test]
fn the_hit_order_depends_on_neither_the_spawn_order_nor_the_thread_count() {
    let (states, seen) = run(Order::Forward, Executor::Single);
    let expected = [
        (5, SMALL, HitOutcome::Full, 2.0),
        (5, LARGE, HitOutcome::Partial, 4.0),
        (9, FIRST_COMMAND, HitOutcome::Full, 1.0),
        (9, SECOND_COMMAND, HitOutcome::Partial, 4.0),
    ]
    .map(|(uuid, damage_type, outcome, health)| Seen {
        target: EntityUuid::from_u128(uuid),
        damage_type,
        outcome,
        health,
    });
    assert_eq!(
        seen, expected,
        "the lower writer key and then the earlier push of one writer give the full hit, targets in UUID order"
    );
    for (order, executor) in [
        (Order::Reverse, Executor::Single),
        (Order::Forward, Executor::Multi),
        (Order::Reverse, Executor::Multi),
    ] {
        assert_eq!(
            run(order, executor),
            (states.clone(), seen.clone()),
            "{order:?} at {executor:?}"
        );
    }
}

#[test]
fn a_filter_changes_the_amounts_and_keeps_the_keys_the_order_and_the_follow_ups() {
    let mut app = scene::app(Executor::Single);
    let [primary, swept, other] = [3, 2, 1].map(|uuid| scene::living_target(&mut app, uuid, 20.0));
    let writer = WriterKey::Command { sequence: 0 };
    let hit = |amount, damage_type| Hit::new(amount, DamageSource::of(damage_type));
    let mut pending = app.world_mut().resource_mut::<PendingHits>();
    let first = pending.push(primary, writer, hit(6.0, LARGE), None);
    let follow_up = pending
        .push_follow_up(first, swept, hit(1.0, SMALL))
        .expect("the primary hit is in the list");
    let last = pending.push(other, writer, hit(4.0, LARGE), None);
    app.add_systems(FixedUpdate, change_amounts.in_set(DamageSet::PacketFilter));

    scene::tick(&mut app);

    let seen: Vec<_> = scene::damaged(&app)
        .into_iter()
        .map(|damaged| (damaged.hit, damaged.target, damaged.report.health))
        .collect();
    assert_eq!(
        seen,
        [
            (first, primary.entity, 3.0),
            (follow_up, swept.entity, 5.0),
            (last, other.entity, 2.0),
        ]
    );
}

fn change_amounts(mut hits: ResMut<PendingHits>) {
    hits.map_amounts(|request: &DamageRequest| match request.follows {
        Some(_) => 5.0,
        None => request.hit.amount * 0.5,
    });
}

#[test]
fn dmg_hit_002_an_amount_that_is_not_finite_keeps_the_old_one_and_zero_does_not_cancel() {
    let cases = [
        (f32::NAN, 6.0),
        (f32::INFINITY, 6.0),
        (f32::NEG_INFINITY, 6.0),
        (-3.0, 0.0),
        (0.0, 0.0),
        (2.0, 2.0),
    ];
    for (changed, lost) in cases {
        let mut app = scene::app(Executor::Single);
        let target = scene::living(&mut app, 1, 20.0);
        let writer = WriterKey::Command { sequence: 0 };
        scene::push(&mut app, scene::request(target, 6.0, LARGE, writer));
        app.world_mut()
            .resource_mut::<PendingHits>()
            .map_amounts(|_| changed);

        scene::tick(&mut app);

        let seen: Vec<_> = scene::damaged(&app)
            .into_iter()
            .map(|damaged| (damaged.report.outcome, damaged.report.health))
            .collect();
        assert_eq!(seen, [(HitOutcome::Full, lost)], "{changed}");
    }
}

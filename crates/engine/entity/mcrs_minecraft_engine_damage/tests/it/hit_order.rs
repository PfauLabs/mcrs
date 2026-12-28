use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_damage::{HealthState, HurtTimersState};
use mcrs_minecraft_engine_damage::{Health, HurtTimers};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;

use crate::scene;
use crate::scene::Executor;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_resource_id::Id;

const SMALL: Id<DamageType> = Id::checked(3, 64).expect("an id");
const LARGE: Id<DamageType> = Id::checked(4, 64).expect("an id");
const FIRST_COMMAND: Id<DamageType> = Id::checked(5, 64).expect("an id");
const SECOND_COMMAND: Id<DamageType> = Id::checked(6, 64).expect("an id");

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    target: EntityUuid,
    damage_type: Id<DamageType>,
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

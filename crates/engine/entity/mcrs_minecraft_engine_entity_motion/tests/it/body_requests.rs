use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_app::Update;
use bevy_ecs::message::Messages;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion::BodyRequestPlugin;
use mcrs_minecraft_engine_entity_motion::MotionPassPlugin;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::RequestAttempt;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::RequestOrder;
use mcrs_minecraft_entity_tick::EntityState;
use mcrs_minecraft_motion_state::BodyState;

struct CallPoints {
    side: &'static str,
    build: fn(&mut App),
    run: fn(&mut App),
}

const CALL_POINTS: [CallPoints; 2] = [
    CallPoints {
        side: "client frame",
        build: |app| {
            app.add_plugins(BodyRequestPlugin);
        },
        run: |app| app.world_mut().run_schedule(Update),
    },
    CallPoints {
        side: "server tick",
        build: |app| {
            ComputeTaskPool::get_or_init(TaskPool::default);
            app.add_plugins(MotionPassPlugin);
        },
        run: |app| {
            app.world_mut().run_schedule(FixedFirst);
            app.world_mut().run_schedule(FixedUpdate);
        },
    },
];

#[test]
fn a_request_waits_one_run_for_its_body_and_then_drops() {
    for points in CALL_POINTS {
        for (misses, velocity) in [(1, DVec3::X), (2, DVec3::ZERO)] {
            let mut app = App::new();
            (points.build)(&mut app);
            let target = app.world_mut().spawn_empty().id();
            app.world_mut().write_message(BodyRequest {
                target,
                order: RequestOrder::Arrival,
                write: BodyWrite::Impulse(DVec3::X),
                attempt: RequestAttempt::First,
            });
            for _ in 0..misses {
                (points.run)(&mut app);
            }
            let state = EntityState::other(EntityUuid::from_u128(1), BodyState::default());
            app.world_mut()
                .entity_mut(target)
                .insert(MotionState(state));
            (points.run)(&mut app);
            let world = app.world();
            let body = world
                .get::<MotionState>(target)
                .expect("the body was inserted");
            let case = format!("{}, {misses} misses", points.side);
            assert_eq!(body.0.body.velocity, velocity, "{case}");
            assert!(
                world.resource::<Messages<BodyRequest>>().is_empty(),
                "{case}: no request is left"
            );
        }
    }
}

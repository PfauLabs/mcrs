use bevy_app::App;
use bevy_app::Update;
use bevy_ecs::message::Messages;
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion::BodyRequestPlugin;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::RequestAttempt;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::RequestOrder;
use mcrs_minecraft_entity_tick::EntityState;
use mcrs_minecraft_motion_state::BodyState;

#[test]
fn a_request_waits_one_run_for_its_body_and_then_drops() {
    for (misses, velocity) in [(1, DVec3::X), (2, DVec3::ZERO)] {
        let mut app = App::new();
        app.add_plugins(BodyRequestPlugin);
        let target = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(BodyRequest {
            target,
            order: RequestOrder::Arrival,
            write: BodyWrite::Impulse(DVec3::X),
            attempt: RequestAttempt::First,
        });
        for _ in 0..misses {
            app.world_mut().run_schedule(Update);
        }
        let state = EntityState::other(EntityUuid::from_u128(1), BodyState::default());
        app.world_mut()
            .entity_mut(target)
            .insert(MotionState(state));
        app.world_mut().run_schedule(Update);
        let world = app.world();
        let body = world
            .get::<MotionState>(target)
            .expect("the body was inserted");
        assert_eq!(body.0.body.velocity, velocity, "{misses} misses");
        assert!(
            world.resource::<Messages<BodyRequest>>().is_empty(),
            "{misses} misses: no request is left"
        );
    }
}

use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_damage::HurtTimersState;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_damage::HurtTimers;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::NoGravity;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::Rest;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_physics_fixtures::StillAi;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;

const TICKS: u32 = 200;
const SEED: u64 = 11;
const SPREAD_HALF: i32 = 2;
const SPREAD_MOBS: u32 = 2_000;
const PENS_MOBS: u32 = 600;
const SPREAD_GOLDEN: u64 = 16_401_701_971_336_824_874;
const PENS_GOLDEN: u64 = 12_744_762_758_326_627_674;
const AT_REST_GOLDEN: u64 = 12_936_653_028_427_709_079;
const AT_REST_WITH_INPUT_GOLDEN: u64 = 5_869_725_903_030_496_340;

fn run(mut scene: TestScene, ticks: u32) -> TestScene {
    for _ in 0..ticks {
        scene.steer();
        scene.step();
    }
    scene
}

fn assert_golden(scene: TestScene, golden: u64) {
    let mut scene = run(scene, TICKS);
    assert_eq!(
        state_hash(&mut scene),
        golden,
        "the state after {TICKS} ticks is the same on every count of threads"
    );
}

fn assert_golden_at_rest(scene: TestScene, golden: u64) {
    let mut scene = run(scene, TICKS);
    let states = states(&mut scene);
    assert!(
        states
            .iter()
            .all(|hashed| matches!(hashed.rest, RestState::Resting(_))),
        "the scene measures a world in which each body is at rest"
    );
    assert_eq!(
        hash_states(&states),
        golden,
        "the state after {TICKS} ticks is the same on every count of threads"
    );
}

struct Hashed {
    key: EntityUuid,
    body: BodyState,
    orientation: OrientationState,
    gait: Option<GaitState>,
    travel: TravelState,
    no_gravity: bool,
    age: u32,
    rest: RestState,
    steering: Steering,
    health: Option<(HealthState, HurtTimersState)>,
    death_time: Option<u8>,
}

fn states(scene: &mut TestScene) -> Vec<Hashed> {
    let world = scene.app.world_mut();
    let mut query = world.query::<(
        (
            &EntityUuid,
            &Body,
            Option<&Orientation>,
            Option<&Gait>,
            &Travel,
            &NoGravity,
            &Age,
            &Rest,
        ),
        Option<&Steering>,
        Option<(&Health, &HurtTimers)>,
        Option<&Dying>,
    )>();
    let mut states: Vec<Hashed> = query
        .iter(world)
        .map(|(parts, steering, health, dying)| {
            let (key, body, orientation, gait, travel, no_gravity, age, rest) = parts;
            Hashed {
                key: *key,
                body: *body.state(),
                orientation: (orientation.map(|orientation| *orientation.state()))
                    .unwrap_or_default(),
                gait: gait.map(|gait| *gait.state()),
                travel: travel.state(),
                no_gravity: no_gravity.get(),
                age: age.get(),
                rest: *rest.state(),
                steering: steering.copied().unwrap_or_default(),
                health: health.map(|(health, timers)| (*health.state(), *timers.state())),
                death_time: dying.map(|dying| dying.state().death_time),
            }
        })
        .collect();
    states.sort_by_key(|hashed| hashed.key);
    states
}

fn state_hash(scene: &mut TestScene) -> u64 {
    hash_states(&states(scene))
}

fn hash_states(states: &[Hashed]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for hashed in states {
        hash_state(&mut hasher, hashed);
    }
    hasher.finish()
}

fn hash_state(hasher: &mut DefaultHasher, hashed: &Hashed) {
    let Hashed {
        key,
        body,
        orientation,
        gait,
        travel,
        no_gravity,
        age,
        rest: _,
        steering,
        health,
        death_time,
    } = hashed;
    hasher.write_u128(key.as_u128());
    for vector in [body.position, body.velocity, body.stuck] {
        for component in vector.to_array() {
            hasher.write_u64(component.to_bits());
        }
    }
    let flags = body.flags;
    for flag in [
        flags.on_ground,
        flags.horizontal_collision,
        flags.vertical_collision,
        flags.below_collision,
        flags.minor_collision,
    ] {
        flag.hash(hasher);
    }
    body.support.map(<[i32; 3]>::from).hash(hasher);
    body.support_missed.hash(hasher);
    hasher.write_u64(body.fall_distance.to_bits());
    gait.is_some().hash(hasher);
    if let Some(gait) = gait {
        let input = steering.input;
        for component in [
            input.sideways,
            input.vertical,
            input.forward,
            steering.speed,
        ] {
            hasher.write_u32(component.to_bits());
        }
        steering.jump.hash(hasher);
        gait.jump_delay.hash(hasher);
        gait.in_powder_snow.hash(hasher);
        hasher.write_u32(gait.stable_head_yaw.to_bits());
        gait.stable_count.hash(hasher);
        for angle in [
            orientation.yaw,
            orientation.pitch,
            orientation.head_yaw,
            orientation.body_yaw,
        ] {
            hasher.write_u32(angle.to_bits());
        }
        travel.hash(hasher);
    }
    no_gravity.hash(hasher);
    age.hash(hasher);
    health.is_some().hash(hasher);
    if let Some((health, timers)) = health {
        for amount in [health.health, health.absorption, timers.last_damage] {
            hasher.write_u32(amount.to_bits());
        }
        timers.damage_cooldown.hash(hasher);
        timers.hurt_time.hash(hasher);
        death_time.hash(hasher);
    }
}

#[test]
fn the_spread_scene_ends_on_the_golden_state_at_1_thread() {
    use_threads(1);
    assert_golden(
        TestScene::spread(SPREAD_HALF, SPREAD_MOBS, SEED).expect("a pig takes a living start"),
        SPREAD_GOLDEN,
    );
}

#[test]
fn the_spread_scene_ends_on_the_golden_state_at_8_threads() {
    use_threads(8);
    assert_golden(
        TestScene::spread(SPREAD_HALF, SPREAD_MOBS, SEED).expect("a pig takes a living start"),
        SPREAD_GOLDEN,
    );
}

#[test]
fn the_pens_scene_ends_on_the_golden_state_at_1_thread() {
    use_threads(1);
    assert_golden(
        TestScene::pens(PENS_MOBS, SEED).expect("a pig takes a living start"),
        PENS_GOLDEN,
    );
}

#[test]
fn the_pens_scene_ends_on_the_golden_state_at_8_threads() {
    use_threads(8);
    assert_golden(
        TestScene::pens(PENS_MOBS, SEED).expect("a pig takes a living start"),
        PENS_GOLDEN,
    );
}

#[test]
fn the_at_rest_scene_ends_on_the_golden_state_at_1_thread() {
    use_threads(1);
    assert_golden_at_rest(
        TestScene::at_rest(SPREAD_HALF, SPREAD_MOBS, SEED).expect("a pig takes a living start"),
        AT_REST_GOLDEN,
    );
}

#[test]
fn the_at_rest_scene_ends_on_the_golden_state_at_8_threads() {
    use_threads(8);
    assert_golden_at_rest(
        TestScene::at_rest(SPREAD_HALF, SPREAD_MOBS, SEED).expect("a pig takes a living start"),
        AT_REST_GOLDEN,
    );
}

#[test]
fn the_at_rest_scene_with_input_ends_on_the_golden_state_at_1_thread() {
    use_threads(1);
    assert_golden_at_rest(
        thinking(
            TestScene::at_rest_with_input(SPREAD_HALF, SPREAD_MOBS, SEED)
                .expect("a pig takes a living start"),
        ),
        AT_REST_WITH_INPUT_GOLDEN,
    );
}

#[test]
fn the_at_rest_scene_with_input_ends_on_the_golden_state_at_8_threads() {
    use_threads(8);
    assert_golden_at_rest(
        thinking(
            TestScene::at_rest_with_input(SPREAD_HALF, SPREAD_MOBS, SEED)
                .expect("a pig takes a living start"),
        ),
        AT_REST_WITH_INPUT_GOLDEN,
    );
}

fn thinking(mut scene: TestScene) -> TestScene {
    let world = scene.app.world_mut();
    let minds = world.query::<&MobAiState<StillAi>>().iter(world).count();
    let bodies = world.query::<&Body>().iter(world).count();
    assert_eq!(minds, bodies, "the AI thinks for each mob of the scene");
    scene
}

mod exhaustive {
    use super::*;

    const HALF: i32 = 16;
    const MOBS: u32 = 100_000;
    const SPREAD_GOLDEN: u64 = 14_872_923_804_424_682_899;
    const PENS_GOLDEN: u64 = 3_916_180_950_028_287_184;
    const AT_REST_GOLDEN: u64 = 4_408_242_684_356_046_103;
    const AT_REST_WITH_INPUT_GOLDEN: u64 = 15_516_615_008_882_692_791;

    #[test]
    fn the_full_spread_scene_ends_on_the_golden_state_at_1_thread() {
        use_threads(1);
        assert_golden(
            TestScene::spread(HALF, MOBS, SEED).expect("a pig takes a living start"),
            SPREAD_GOLDEN,
        );
    }

    #[test]
    fn the_full_spread_scene_ends_on_the_golden_state_at_8_threads() {
        use_threads(8);
        assert_golden(
            TestScene::spread(HALF, MOBS, SEED).expect("a pig takes a living start"),
            SPREAD_GOLDEN,
        );
    }

    #[test]
    fn the_full_pens_scene_ends_on_the_golden_state_at_1_thread() {
        use_threads(1);
        assert_golden(
            TestScene::pens(MOBS, SEED).expect("a pig takes a living start"),
            PENS_GOLDEN,
        );
    }

    #[test]
    fn the_full_pens_scene_ends_on_the_golden_state_at_8_threads() {
        use_threads(8);
        assert_golden(
            TestScene::pens(MOBS, SEED).expect("a pig takes a living start"),
            PENS_GOLDEN,
        );
    }

    #[test]
    fn the_full_at_rest_scene_ends_on_the_golden_state_at_1_thread() {
        use_threads(1);
        assert_golden_at_rest(
            TestScene::at_rest(HALF, MOBS, SEED).expect("a pig takes a living start"),
            AT_REST_GOLDEN,
        );
    }

    #[test]
    fn the_full_at_rest_scene_ends_on_the_golden_state_at_8_threads() {
        use_threads(8);
        assert_golden_at_rest(
            TestScene::at_rest(HALF, MOBS, SEED).expect("a pig takes a living start"),
            AT_REST_GOLDEN,
        );
    }

    #[test]
    fn the_full_at_rest_scene_with_input_ends_on_the_golden_state_at_1_thread() {
        use_threads(1);
        assert_golden_at_rest(
            thinking(
                TestScene::at_rest_with_input(HALF, MOBS, SEED)
                    .expect("a pig takes a living start"),
            ),
            AT_REST_WITH_INPUT_GOLDEN,
        );
    }

    #[test]
    fn the_full_at_rest_scene_with_input_ends_on_the_golden_state_at_8_threads() {
        use_threads(8);
        assert_golden_at_rest(
            thinking(
                TestScene::at_rest_with_input(HALF, MOBS, SEED)
                    .expect("a pig takes a living start"),
            ),
            AT_REST_WITH_INPUT_GOLDEN,
        );
    }
}

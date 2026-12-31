use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_damage::HurtTimersState;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_entity_motion::NoGravity;
use mcrs_minecraft_engine_health::Dying;
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_health::HurtTimers;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_entity_key::EntityUuid;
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
const SPREAD_GOLDEN: u64 = 16_425_544_107_973_356_653;
const PENS_GOLDEN: u64 = 12_744_762_758_326_627_674;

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

struct Hashed {
    key: EntityUuid,
    state: BodyState,
    orientation: OrientationState,
    gait: Option<GaitState>,
    travel: TravelState,
    no_gravity: bool,
    age: u32,
    steering: Steering,
    health: Option<(HealthState, HurtTimersState)>,
    death_time: Option<u8>,
}

fn states(scene: &mut TestScene) -> Vec<Hashed> {
    let world = scene.app.world_mut();
    let mut query = world.query::<(
        (
            &EntityUuid,
            Kinematics,
            Option<&Gait>,
            Option<&NoAi>,
            &NoGravity,
            &Age,
        ),
        Option<&Steering>,
        Option<(&Health, &HurtTimers)>,
        Option<&Dying>,
    )>();
    let mut states: Vec<Hashed> = query
        .iter(world)
        .map(|(parts, steering, health, dying)| {
            let (key, kinematics, gait, no_ai, no_gravity, age) = parts;
            let travel = if no_ai == Some(&NoAi(true)) {
                TravelState::Closed
            } else {
                TravelState::Open
            };
            Hashed {
                key: *key,
                state: kinematics.state(),
                orientation: kinematics.orientation().unwrap_or_default(),
                gait: gait.map(|gait| *gait.state()),
                travel,
                no_gravity: no_gravity.0,
                age: age.get(),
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
        state,
        orientation,
        gait,
        travel,
        no_gravity,
        age,
        steering,
        health,
        death_time,
    } = hashed;
    hasher.write_u128(key.as_u128());
    for vector in [state.position, state.velocity, state.stuck] {
        for component in vector.to_array() {
            hasher.write_u64(component.to_bits());
        }
    }
    let flags = state.flags;
    for flag in [
        flags.on_ground,
        flags.horizontal_collision,
        flags.vertical_collision,
        flags.below_collision,
        flags.minor_collision,
    ] {
        flag.hash(hasher);
    }
    state.support.map(|pos| pos.to_array()).hash(hasher);
    state.support_missed.hash(hasher);
    hasher.write_u64(state.fall_distance.to_bits());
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
fn the_spread_scene_ends_on_the_golden_state_at_8_threads() {
    use_threads(8);
    assert_golden(
        TestScene::spread(SPREAD_HALF, SPREAD_MOBS, SEED),
        SPREAD_GOLDEN,
    );
}

#[test]
fn the_pens_scene_ends_on_the_golden_state_at_8_threads() {
    use_threads(8);
    assert_golden(TestScene::pens(PENS_MOBS, SEED), PENS_GOLDEN);
}

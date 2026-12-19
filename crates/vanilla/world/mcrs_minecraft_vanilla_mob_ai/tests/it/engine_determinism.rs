use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::EntityCommands;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::spawn_body;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::AiBody;
use mcrs_minecraft_engine_mob_ai::AiDriver;
use mcrs_minecraft_engine_mob_ai::AiPanicCauses;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_engine_physics::mob_body;
use mcrs_minecraft_engine_physics::mob_health;
use mcrs_minecraft_engine_physics::mob_row;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_vanilla_mob_ai::PigGoals;

const PIGS: u32 = 2000;
const TICKS: u64 = 200;
const SHORT_TICKS: u64 = 60;
const HALF_TILES: i32 = 3;
const CACTUS: u32 = 7;
const HIT_TICK: u64 = 50;
const SHORT_GOLDEN: u64 = 2_788_719_180_362_036_079;
const LONG_GOLDEN: u64 = 1_194_055_078_155_025_282;

fn pig_goals(kind: &'static EntityTypeData) -> Option<PigGoals> {
    (kind.entity_type == EntityType::Pig).then(PigGoals::default)
}

fn positions() -> Vec<DVec3> {
    let edge = f64::from(HALF_TILES * 32 - 2);
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut unit = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..PIGS)
        .map(|_| {
            let x = (unit() * 2.0 - 1.0) * edge;
            let z = (unit() * 2.0 - 1.0) * edge;
            DVec3::new(x, f64::from(FLOOR), z)
        })
        .collect()
}

struct Run {
    scene: TestScene,
    struck: Vec<Entity>,
}

impl Run {
    fn new(order: &[u32]) -> Self {
        Self::starting_at(order, 1)
    }

    fn starting_at(order: &[u32], game_time: i64) -> Self {
        let mut scene = TestScene::new(HALF_TILES, 0, 0, 1);
        scene
            .app
            .add_plugins(MobAiPlugin::new(pig_goals, PANIC_CAUSES));
        let ai = AiDriver::new(WorldSeed(42), pig_goals);
        let world = scene.app.world_mut();
        world.insert_resource(AiPanicCauses::<PigGoals>::new([CACTUS]));
        world.insert_resource(ai);
        world.insert_resource(GameTime(game_time));
        world.spawn((
            Player,
            Owner(PlayerSession(1)),
            EntityUuid::from_u128(u128::MAX),
            Transform {
                translation: DVec3::new(0.5, f64::from(FLOOR), 0.5),
                ..Transform::IDENTITY
            },
            Pose::Standing,
        ));
        let positions = positions();
        let mut struck = Vec::new();
        for &index in order {
            let Some(&position) = positions.get(index as usize) else {
                continue;
            };
            let row = mob_row(&EntityTypeData::PIG);
            let key = EntityUuid::from_u128(u128::from(index));
            let entity = world
                .spawn((
                    key,
                    Age::new(0),
                    MotionKind(row),
                    MotionId(EntityId(u64::from(index))),
                    Mob {
                        kind: &EntityTypeData::PIG,
                        uuid: u128::from(index),
                        looks: MobLooks::default(),
                        custom_name: None,
                        tags: Vec::new(),
                    },
                ))
                .id();
            spawn_body(world.commands().entity(entity), mob_body(position));
            spawn_pig_attributes(world.commands().entity(entity));
            spawn_health(
                world.commands().entity(entity),
                InitialHealth::new(mob_health(&EntityTypeData::PIG).health),
            );
            world.flush();
            if index < 40 {
                struck.push(entity);
            }
        }
        Self { scene, struck }
    }

    fn tick(&mut self, tick: u64) -> u64 {
        if tick + 1 == HIT_TICK {
            let world = self.scene.app.world_mut();
            for &entity in &self.struck {
                let key = *world.get::<EntityUuid>(entity).expect("a key");
                let body = *world.get::<Body>(entity).expect("a body").state();
                let target = HitTarget {
                    entity,
                    key,
                    position: body.position,
                };
                world.resource_mut::<PendingHits>().push(
                    target,
                    WriterKey::Command { sequence: 0 },
                    HIT_TICK,
                    Hit::new(1.0, DamageSource::of(CACTUS)),
                    None,
                );
            }
        }
        self.scene
            .app
            .world_mut()
            .insert_resource(GameTime(i64::try_from(tick).unwrap()));
        self.scene.step();
        self.hash()
    }

    fn mobs(&mut self) -> Vec<(EntityId, BodyState, OrientationState)> {
        let world = self.scene.app.world_mut();
        let mut query =
            world.query_filtered::<(&MotionId, &EntityUuid, &Body, &Orientation), With<Gait>>();
        let mut mobs: Vec<(EntityUuid, EntityId, BodyState, OrientationState)> = query
            .iter(world)
            .map(|(id, key, body, orientation)| (*key, id.0, *body.state(), *orientation.state()))
            .collect();
        mobs.sort_by_key(|(key, ..)| *key);
        mobs.into_iter()
            .map(|(_, id, body, orientation)| (id, body, orientation))
            .collect()
    }

    fn hash(&mut self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for (id, body, orientation) in self.mobs() {
            id.hash(&mut hasher);
            body.position.to_array().map(f64::to_bits).hash(&mut hasher);
            [
                orientation.yaw,
                orientation.pitch,
                orientation.head_yaw,
                orientation.body_yaw,
            ]
            .map(f32::to_bits)
            .hash(&mut hasher);
        }
        let world = self.scene.app.world_mut();
        let mut query = world.query::<(&EntityUuid, &MotionId, &MobAiState<PigGoals>)>();
        let mut entries: Vec<_> = query.iter(world).collect();
        entries.sort_unstable_by_key(|(key, ..)| **key);
        for (_, id, ai) in entries {
            id.0.hash(&mut hasher);
            ai.0.hash(&mut hasher);
        }
        hasher.finish()
    }

    fn ai(&self) -> &AiDriver<PigGoals> {
        self.scene.app.world().resource::<AiDriver<PigGoals>>()
    }

    fn positions(&mut self) -> Vec<DVec3> {
        self.mobs()
            .into_iter()
            .map(|(_, body, _)| body.position)
            .collect()
    }
}

struct Crowd {
    hash: u64,
    walked: usize,
}

fn forward() -> Vec<u32> {
    (0..PIGS).collect()
}

fn run_orders(ticks: u64, orders: &[Vec<u32>]) -> Crowd {
    let mut runs: Vec<Run> = orders.iter().map(|order| Run::new(order)).collect();
    let start = runs[0].positions();
    let mut hash = 0;
    for tick in 1..=ticks {
        let hashes: Vec<u64> = runs.iter_mut().map(|run| run.tick(tick)).collect();
        assert!(
            hashes.iter().all(|other| *other == hashes[0]),
            "tick {tick}: the hashes of the spawn orders differ: {hashes:?}"
        );
        hash = hashes[0];
    }
    let end = runs[0].positions();
    let walked = start
        .iter()
        .zip(&end)
        .filter(|(from, to)| from.with_y(0.0).distance(to.with_y(0.0)) > 1.0)
        .count();
    Crowd { hash, walked }
}

fn assert_short_crowd(crowd: &Crowd) {
    assert_eq!(
        crowd.hash, SHORT_GOLDEN,
        "every thread count and spawn order ends on the same state"
    );
    assert!(
        crowd.walked > 0,
        "the pigs near the player and the hit pigs walk: {}",
        crowd.walked
    );
}

#[test]
fn the_ai_of_a_crowd_ends_on_the_golden_state_at_1_thread() {
    use_threads(1);
    assert_short_crowd(&run_orders(SHORT_TICKS, &[forward()]));
}

#[test]
fn the_ai_of_a_crowd_ends_on_the_golden_state_at_8_threads_in_any_spawn_order() {
    use_threads(8);
    let reversed: Vec<u32> = (0..PIGS).rev().collect();
    let mut interleaved: Vec<u32> = (0..PIGS).filter(|index| index % 2 == 1).collect();
    interleaved.extend((0..PIGS).filter(|index| index % 2 == 0));
    assert_short_crowd(&run_orders(
        SHORT_TICKS,
        &[forward(), reversed, interleaved],
    ));
}

struct SecondAi(PigGoals);

impl MobAi for SecondAi {
    fn rules(&self) -> &'static AiRules {
        self.0.rules()
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.0.evaluate(turn, intents);
    }
}

fn second_ai(kind: &'static EntityTypeData) -> Option<SecondAi> {
    (kind.entity_type == EntityType::Pig).then(|| SecondAi(PigGoals::default()))
}

#[test]
fn two_ai_plugins_share_an_app_and_a_pig_gets_the_first_ai() {
    use_threads(1);
    let mut scene = TestScene::new(1, 0, 0, 1);
    scene
        .app
        .add_plugins(MobAiPlugin::new(pig_goals, PANIC_CAUSES))
        .add_plugins(MobAiPlugin::new(second_ai, PANIC_CAUSES))
        .insert_resource(AiDriver::new(WorldSeed(42), pig_goals))
        .insert_resource(AiDriver::new(WorldSeed(42), second_ai))
        .insert_resource(GameTime(1));
    let row = mob_row(&EntityTypeData::PIG);
    let key = EntityUuid::from_u128(1);
    let world = scene.app.world_mut();
    let pig = world
        .spawn((
            key,
            Age::new(0),
            MotionKind(row),
            MotionId(EntityId(1)),
            Mob {
                kind: &EntityTypeData::PIG,
                uuid: 1,
                looks: MobLooks::default(),
                custom_name: None,
                tags: Vec::new(),
            },
        ))
        .id();
    let start = mob_body(DVec3::new(0.5, f64::from(FLOOR), 0.5));
    spawn_body(world.commands().entity(pig), start);
    spawn_pig_attributes(world.commands().entity(pig));
    spawn_health(
        world.commands().entity(pig),
        InitialHealth::new(mob_health(&EntityTypeData::PIG).health),
    );
    world.flush();
    for tick in 1..=5 {
        scene.app.world_mut().insert_resource(GameTime(tick));
        scene.step();
    }
    let pig = scene.app.world().entity(pig);
    assert!(
        pig.contains::<MobAiState<PigGoals>>(),
        "the first plugin admits the pig"
    );
    assert!(
        !pig.contains::<MobAiState<SecondAi>>(),
        "the second plugin leaves the pig alone"
    );
    assert_eq!(
        scene.app.world().resource::<AiDriver<PigGoals>>().tick(),
        Some(5),
        "the schedule ran the first think system"
    );
}

#[test]
fn a_held_pig_does_no_ai_step_and_steps_again_in_the_tick_it_is_released() {
    use_threads(1);
    let mut scene = TestScene::new(1, 0, 0, 1);
    scene
        .app
        .add_plugins(MobAiPlugin::new(pig_goals, PANIC_CAUSES))
        .insert_resource(AiDriver::new(WorldSeed(42), pig_goals))
        .insert_resource(GameTime(1));
    let row = mob_row(&EntityTypeData::PIG);
    let world = scene.app.world_mut();
    let pig = world
        .spawn((
            EntityUuid::from_u128(1),
            Age::new(0),
            MotionKind(row),
            MotionId(EntityId(1)),
            MotionHold,
            Mob {
                kind: &EntityTypeData::PIG,
                uuid: 1,
                looks: MobLooks::default(),
                custom_name: None,
                tags: Vec::new(),
            },
        ))
        .id();
    let start = mob_body(DVec3::new(0.5, f64::from(FLOOR), 0.5));
    spawn_body(world.commands().entity(pig), start);
    spawn_pig_attributes(world.commands().entity(pig));
    spawn_health(
        world.commands().entity(pig),
        InitialHealth::new(mob_health(&EntityTypeData::PIG).health),
    );
    world.flush();
    let mut idle_times = Vec::new();
    for tick in 1..=5 {
        if tick == 4 {
            scene.app.world_mut().entity_mut(pig).remove::<MotionHold>();
        }
        scene.app.world_mut().insert_resource(GameTime(tick));
        scene.step();
        idle_times.push(
            scene
                .app
                .world()
                .get::<AiBody>(pig)
                .map(|body| body.idle_time),
        );
    }
    assert_eq!(
        idle_times,
        [Some(0), Some(0), Some(0), Some(1), Some(2)],
        "a mob that the motion pass does not step in a tick does no AI step in it, and one that it \
         steps again does its AI step in that same tick"
    );
}

#[test]
fn the_ai_takes_its_ticks_from_the_game_time() {
    use_threads(1);
    let mut run = Run::starting_at(&[0], 500);
    run.tick(500);
    assert_eq!(
        run.ai().tick(),
        Some(500),
        "the pass of game time 500 has the issue tick 500"
    );
}

#[derive(Clone, Copy, Default)]
struct PigSample {
    panicking: bool,
    has_path: bool,
    position: DVec3,
}

impl Run {
    fn all_pigs(&mut self) {
        let world = self.scene.app.world_mut();
        self.struck = world
            .query_filtered::<Entity, bevy_ecs::query::With<Mob>>()
            .iter(world)
            .collect();
    }

    fn samples(&self) -> Vec<PigSample> {
        let world = self.scene.app.world();
        self.struck
            .iter()
            .map(|&pig| PigSample {
                panicking: world
                    .get::<MobAiState<PigGoals>>(pig)
                    .is_some_and(|ai| ai.0.selector().is_running(0)),
                has_path: world
                    .get::<AiBody>(pig)
                    .is_some_and(|body| body.control.has_path()),
                position: world
                    .get::<Body>(pig)
                    .map_or(DVec3::ZERO, |body| body.state().position),
            })
            .collect()
    }
}

#[test]
fn a_hit_pig_panics_at_its_next_evaluation_and_calms_down_when_the_record_expires() {
    use_threads(1);
    let order: Vec<u32> = (0..1_000).collect();
    let mut run = Run::new(&order);
    run.all_pigs();
    let pigs = run.struck.len();
    let mut history = vec![run.samples()];
    for tick in 1..=HIT_TICK + 111 {
        run.tick(tick);
        history.push(run.samples());
    }
    let sample = |tick: u64, pig: usize| {
        history
            .get(tick as usize)
            .and_then(|samples| samples.get(pig))
            .copied()
            .unwrap_or_default()
    };
    let first: Vec<u64> = (0..pigs)
        .filter_map(|pig| (1..=HIT_TICK + 111).find(|&tick| sample(tick, pig).panicking))
        .collect();
    assert!(
        first.iter().all(|&tick| tick + 1 >= HIT_TICK),
        "no pig panics before the tick that applies the hit"
    );
    let prompt = first.iter().filter(|&&tick| tick <= HIT_TICK).count() as f64 / pigs as f64;
    assert!(
        (0.64..=0.74).contains(&prompt),
        "the first evaluation after the hit starts the panic unless all 10 tries of D(5, 4) fail, \
         1 - (8/9)^10 = 0.69; got {prompt}"
    );
    let started = |tick: u64, pig: usize| {
        let now = sample(tick, pig);
        now.panicking && !sample(tick - 1, pig).panicking
    };
    let last = (1..=HIT_TICK + 111)
        .filter(|&tick| (0..pigs).any(|pig| started(tick, pig)))
        .max();
    assert!(
        last.is_some_and(|last| last <= HIT_TICK + 40),
        "a panic starts only while the record is fresh: {last:?}"
    );
    let mut ends = 0_u32;
    let mut renewed = 0_u32;
    for pig in 0..pigs {
        for end in HIT_TICK..=HIT_TICK + 36 {
            let at = sample(end, pig);
            if !at.panicking || at.has_path || !sample(end - 1, pig).has_path {
                continue;
            }
            ends += 1;
            if sample(end + 1, pig).has_path || sample(end + 2, pig).has_path {
                renewed += 1;
            }
        }
    }
    let renewal = f64::from(renewed) / f64::from(ends);
    assert!(
        ends > 300 && (0.64..=0.74).contains(&renewal),
        "a panic path that ends while the record is fresh gets a new path in the next full \
         evaluation, one of the next 2 ticks, unless all 10 tries of D(5, 4) fail, \
         1 - (8/9)^10 = 0.69; got {renewed} of {ends} = {renewal}"
    );
    let calm_from = (0..=HIT_TICK + 111)
        .filter(|&tick| (0..pigs).any(|pig| sample(tick, pig).panicking))
        .max()
        .map_or(HIT_TICK, |tick| tick + 1);
    assert!(
        calm_from <= HIT_TICK + 111,
        "every pig is calm 111 ticks after the hit; the last panics until {calm_from}"
    );
}

#[test]
fn a_pig_moves_in_the_tick_in_which_its_panic_starts() {
    use_threads(1);
    let order: Vec<u32> = (0..1_000).collect();
    let mut run = Run::new(&order);
    run.all_pigs();
    let mut before = run.samples();
    let mut starts = 0_u32;
    let mut moved = 0_u32;
    for tick in 1..=HIT_TICK + 2 {
        run.tick(tick);
        let after = run.samples();
        for (was, now) in before.iter().zip(&after) {
            if was.panicking || was.has_path || !now.panicking || !now.has_path {
                continue;
            }
            starts += 1;
            if was.position.with_y(0.0) != now.position.with_y(0.0) {
                moved += 1;
            }
        }
        before = after;
    }
    assert!(
        starts > 300 && moved == starts,
        "the tick that starts the panic applies its path and steers the pig, so each pig that \
         gets its first path moves in that step; {moved} of {starts} moved"
    );
}

mod exhaustive {
    use super::*;

    fn assert_long_crowd(threads: usize) {
        use_threads(threads);
        let crowd = run_orders(TICKS, &[forward()]);
        assert_eq!(
            crowd.hash, LONG_GOLDEN,
            "every thread count ends on the same state"
        );
        assert!(
            crowd.walked > 20,
            "the pigs near the player and the hit pigs walk: {}",
            crowd.walked
        );
    }

    #[test]
    fn the_ai_of_a_crowd_ends_on_the_golden_state_at_1_thread_in_a_long_run() {
        assert_long_crowd(1);
    }

    #[test]
    fn the_ai_of_a_crowd_ends_on_the_golden_state_at_8_threads_in_a_long_run() {
        assert_long_crowd(8);
    }

    #[test]
    fn the_ai_of_a_crowd_ends_on_the_golden_state_at_16_threads_in_a_long_run() {
        assert_long_crowd(16);
    }
}

fn spawn_pig_attributes(entity: EntityCommands) {
    if let Some(bases) = EntityTypeData::PIG.attribute_bases() {
        spawn_attributes(entity, AttributeInstances::new(bases));
    }
}

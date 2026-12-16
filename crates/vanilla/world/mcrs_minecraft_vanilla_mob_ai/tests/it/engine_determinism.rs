use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

use bevy_ecs::entity::Entity;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPoolBuilder;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_damage::HitRecord;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::DamageRequest;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::MobIntent;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::AiDriver;
use mcrs_minecraft_engine_mob_ai::AiPanicCauses;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_physics::mob_body;
use mcrs_minecraft_engine_physics::mob_row;
use mcrs_minecraft_engine_physics::mob_vitals;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerView;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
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

fn use_threads(threads: usize) {
    ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(threads).build());
    assert_eq!(
        ComputeTaskPool::get().thread_num(),
        threads,
        "each test runs in its own process, so it sets the size of the pool"
    );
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
                    MotionState(mob_body(&EntityTypeData::PIG, &row, key, position)),
                    MotionKind(row),
                    MotionId(EntityId(u64::from(index))),
                    MobIntent::default(),
                    mob_vitals(&EntityTypeData::PIG),
                    HitRecord::default(),
                    Mob {
                        kind: &EntityTypeData::PIG,
                        uuid: u128::from(index),
                        looks: MobLooks::default(),
                        custom_name: None,
                        tags: Vec::new(),
                    },
                ))
                .id();
            if index < 40 {
                struck.push(entity);
            }
        }
        Self { scene, struck }
    }

    fn tick(&mut self, tick: u64) -> u64 {
        if tick + 1 == HIT_TICK {
            let mut pending = self.scene.app.world_mut().resource_mut::<PendingHits>();
            for &entity in &self.struck {
                pending.push(DamageRequest::new(
                    entity,
                    Hit::new(1.0, DamageSource::of(CACTUS)),
                    WriterKey::Command { sequence: 0 },
                    HIT_TICK,
                    0,
                ));
            }
        }
        self.scene
            .app
            .world_mut()
            .insert_resource(GameTime(i64::try_from(tick).unwrap()));
        self.scene.step();
        self.hash()
    }

    fn mobs(&mut self) -> Vec<(EntityId, MotionState)> {
        let world = self.scene.app.world_mut();
        let mut query = world.query::<(&MotionId, &MotionState)>();
        let mut mobs: Vec<(EntityId, MotionState)> = query
            .iter(world)
            .filter(|(_, state)| state.0.living.is_some())
            .map(|(id, state)| (id.0, *state))
            .collect();
        mobs.sort_by_key(|(_, state)| state.0.key);
        mobs
    }

    fn hash(&mut self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for (id, state) in self.mobs() {
            id.hash(&mut hasher);
            let state = state.0;
            state
                .body
                .position
                .to_array()
                .map(f64::to_bits)
                .hash(&mut hasher);
            if let Some(living) = state.living {
                [
                    living.orientation.yaw,
                    living.orientation.pitch,
                    living.orientation.head_yaw,
                    living.orientation.body_yaw,
                ]
                .map(f32::to_bits)
                .hash(&mut hasher);
            }
        }
        let world = self.scene.app.world_mut();
        let mut query = world.query::<(&MotionState, &MotionId, &MobAiState<PigGoals>)>();
        let mut entries: Vec<_> = query.iter(world).collect();
        entries.sort_unstable_by_key(|(state, ..)| state.0.key);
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
            .map(|(_, state)| state.0.body.position)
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
        P: PlayerView + ?Sized,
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
    let pig = scene
        .app
        .world_mut()
        .spawn((
            MotionState(mob_body(
                &EntityTypeData::PIG,
                &row,
                key,
                DVec3::new(0.5, f64::from(FLOOR), 0.5),
            )),
            MotionKind(row),
            MotionId(EntityId(1)),
            MobIntent::default(),
            mob_vitals(&EntityTypeData::PIG),
            HitRecord::default(),
            Mob {
                kind: &EntityTypeData::PIG,
                uuid: 1,
                looks: MobLooks::default(),
                custom_name: None,
                tags: Vec::new(),
            },
        ))
        .id();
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

#[test]
fn a_hit_pig_panics_at_its_next_evaluation_and_calms_down_when_the_record_expires() {
    use_threads(1);
    let order: Vec<u32> = (0..1_000).collect();
    let mut run = Run::new(&order);
    let world = run.scene.app.world_mut();
    run.struck = world
        .query_filtered::<Entity, bevy_ecs::query::With<Mob>>()
        .iter(world)
        .collect();
    let pigs = run.struck.len();
    let mut starts = vec![Vec::new(); pigs];
    let mut panicking = vec![false; pigs];
    let mut calm_from = HIT_TICK;
    for tick in 1..=HIT_TICK + 111 {
        run.tick(tick);
        let world = run.scene.app.world();
        for (index, &pig) in run.struck.iter().enumerate() {
            let now = world
                .get::<MobAiState<PigGoals>>(pig)
                .is_some_and(|ai| ai.0.selector().is_running(0));
            if now && !panicking[index] {
                starts[index].push(tick);
            }
            if now {
                calm_from = tick + 1;
            }
            panicking[index] = now;
        }
    }
    let first: Vec<u64> = starts
        .iter()
        .filter_map(|ticks| ticks.first().copied())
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
    let last = starts.iter().flatten().max().copied();
    assert!(
        last.is_some_and(|last| last <= HIT_TICK + 40),
        "a panic starts only while the record is fresh: {last:?}"
    );
    let restarted = starts.iter().filter(|ticks| ticks.len() >= 2).count();
    assert!(
        restarted * 4 > pigs,
        "a path that ends while the record is fresh starts the panic again: {restarted} pigs"
    );
    assert!(
        calm_from <= HIT_TICK + 111,
        "every pig is calm 111 ticks after the hit; the last panics until {calm_from}"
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

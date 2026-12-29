use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_resource_id::Id;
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
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_damage::type_max_health;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_entity_motion::spawn_server_entity;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::AiPanicCauses;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_engine_mob_navigation::PathBudget;
use mcrs_minecraft_engine_physics::mob_start;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::moving_state;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::MobFlags;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_vanilla_mob_goals::PANIC;
use mcrs_minecraft_vanilla_mobs::FarmAnimalGoals;

use crate::pig_mind::default_for_kind;
use crate::pig_mind::pig_mind;

const PIGS: u32 = 2000;
const SHORT_TICKS: u64 = 60;
const HALF_TILES: i32 = 3;
const CACTUS: Id<DamageType> = Id::checked(7, 8).expect("an id");
const HIT_TICK: u64 = 50;
const SHORT_GOLDEN: u64 = 811_621_731_524_703_454;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    tick: u64,
    idle_time: u32,
    in_panic: bool,
    path: Progress,
    damage_tick: Option<u64>,
    walk: bool,
    panic: Option<Panic>,
}

struct Watched {
    goals: FarmAnimalGoals,
    seen: Vec<Seen>,
}

impl MobAi for Watched {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(PANIC_CAUSES);

    fn rules(&self) -> &'static AiRules {
        self.goals.rules()
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        self.goals.goals()
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        scratch: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.goals.evaluate(turn, goals, intents, scratch);
        self.seen.push(Seen {
            tick: turn.tick,
            idle_time: turn.view.idle_time,
            in_panic: turn.view.flags.contains(MobFlags::IN_PANIC),
            path: turn.view.path,
            damage_tick: turn.view.damage.map(|damage| damage.tick),
            walk: matches!(intents.path, Some(PathIntent::Go(_))),
            panic: intents.panic,
        });
    }

    fn tick<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.goals.tick(turn, goals, intents);
    }
}

fn watched() -> Watched {
    Watched {
        goals: pig_mind(),
        seen: Vec::new(),
    }
}

fn seen(scene: &TestScene, pig: Entity) -> Vec<Seen> {
    scene
        .app
        .world()
        .get::<MobAiState<Watched>>(pig)
        .map(|ai| ai.0.seen.clone())
        .unwrap_or_default()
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
        Self::starting_at(order, 1, pig_mind)
    }

    fn starting_at<A>(order: &[u32], game_time: i64, mind: fn() -> A) -> Self
    where
        A: MobAi + Send + Sync + 'static,
    {
        let mut scene = TestScene::new(HALF_TILES, 0, 0, 1);
        default_for_kind(&mut scene.app, EntityType::Pig, mind);
        let world = scene.app.world_mut();
        world.insert_resource(AiPanicCauses::<A>::new([CACTUS]));
        world.insert_resource(WorldSeed(42));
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
            let key = EntityUuid::from_u128(u128::from(index));
            let entity = world.spawn((Age::new(0), MotionId(EntityId(index)))).id();
            spawn_server_entity(
                world.commands().entity(entity),
                key,
                EntityType::Pig,
                mob_start(position),
            );
            world.commands().entity(entity).insert(pig_mob());
            spawn_pig_attributes(world.commands().entity(entity));
            spawn_health(
                world.commands().entity(entity),
                InitialHealth::new(type_max_health(EntityType::Pig)),
            );
            world.flush();
            if index < 40 {
                struck.push(entity);
            }
        }
        Self { scene, struck }
    }

    fn strike(&mut self) {
        for &entity in &self.struck {
            self.scene
                .hit(entity, Hit::new(1.0, DamageSource::of(CACTUS)))
                .expect("a struck pig has a key and a body");
        }
    }

    fn tick(&mut self, tick: u64) -> u64 {
        if tick + 1 == HIT_TICK {
            self.strike();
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
        let mut query = world.query_filtered::<(&MotionId, &EntityUuid, Kinematics), With<Gait>>();
        let mut mobs: Vec<(EntityUuid, EntityId, BodyState, OrientationState)> = query
            .iter(world)
            .map(|(id, key, kinematics)| {
                (
                    *key,
                    id.0,
                    kinematics.state(),
                    kinematics.orientation().expect("a mob turns"),
                )
            })
            .collect();
        mobs.sort_by_key(|(key, ..)| *key);
        mobs.into_iter()
            .map(|(_, id, kinematics, orientation)| (id, kinematics, orientation))
            .collect()
    }

    fn hash(&mut self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for (id, state, orientation) in self.mobs() {
            id.hash(&mut hasher);
            state
                .position
                .to_array()
                .map(f64::to_bits)
                .hash(&mut hasher);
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
        let mut query = world.query::<(
            &EntityUuid,
            &MotionId,
            &MobAiState<FarmAnimalGoals>,
            &MobGoals,
        )>();
        let mut entries: Vec<_> = query.iter(world).collect();
        entries.sort_unstable_by_key(|(key, ..)| **key);
        for (_, id, ai, goals) in entries {
            id.0.hash(&mut hasher);
            ai.0.hash(&mut hasher);
            goals.hash(&mut hasher);
        }
        hasher.finish()
    }

    fn positions(&mut self) -> Vec<DVec3> {
        self.mobs()
            .into_iter()
            .map(|(_, state, _)| state.position)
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

struct SecondAi(FarmAnimalGoals);

impl MobAi for SecondAi {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(PANIC_CAUSES);

    fn rules(&self) -> &'static AiRules {
        self.0.rules()
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        self.0.goals()
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        scratch: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.0.evaluate(turn, goals, intents, scratch);
    }

    fn tick<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        self.0.tick(turn, goals, intents);
    }
}

fn give_both_default_minds(add: On<Add<Mob>>, mut commands: Commands) {
    commands
        .entity(add.event().entity)
        .set_default_mind(watched())
        .set_default_mind(SecondAi(pig_mind()));
}

fn one_pig(scene: &mut TestScene, held: bool) -> Entity {
    let world = scene.app.world_mut();
    let pig = world.spawn((Age::new(0), MotionId(EntityId(1)))).id();
    if held {
        world.entity_mut(pig).insert(MotionHold);
    }
    let start = mob_start(DVec3::new(0.5, f64::from(FLOOR), 0.5));
    spawn_server_entity(
        world.commands().entity(pig),
        EntityUuid::from_u128(1),
        EntityType::Pig,
        start,
    );
    world.commands().entity(pig).insert(pig_mob());
    spawn_pig_attributes(world.commands().entity(pig));
    spawn_health(
        world.commands().entity(pig),
        InitialHealth::new(type_max_health(EntityType::Pig)),
    );
    world.flush();
    pig
}

#[test]
fn two_ai_plugins_share_an_app_and_a_pig_gets_the_first_default_mind() {
    use_threads(1);
    let mut scene = TestScene::new(1, 0, 0, 1);
    scene
        .app
        .add_plugins(MobAiPlugin::<Watched>::default())
        .add_plugins(MobAiPlugin::<SecondAi>::default())
        .add_observer(give_both_default_minds)
        .insert_resource(WorldSeed(42))
        .insert_resource(GameTime(1));
    let pig = one_pig(&mut scene, false);
    for tick in 1..=5 {
        scene.app.world_mut().insert_resource(GameTime(tick));
        scene.step();
    }
    assert!(
        !scene
            .app
            .world()
            .entity(pig)
            .contains::<MobAiState<SecondAi>>(),
        "the second default mind leaves the pig alone"
    );
    let ticks: Vec<u64> = seen(&scene, pig).iter().map(|seen| seen.tick).collect();
    assert!(
        ticks.first() == Some(&1) && ticks.last() >= Some(&4),
        "the first default mind holds and its think system runs in each tick: {ticks:?}"
    );
}

#[test]
fn a_host_without_a_world_seed_still_thinks() {
    use_threads(1);
    let mut scene = TestScene::new(1, 0, 0, 1);
    default_for_kind(&mut scene.app, EntityType::Pig, watched);
    scene.app.insert_resource(GameTime(1));
    let pig = one_pig(&mut scene, false);
    for tick in 1..=3 {
        scene.app.world_mut().insert_resource(GameTime(tick));
        scene.step();
    }
    let ticks: Vec<u64> = seen(&scene, pig).iter().map(|seen| seen.tick).collect();
    assert_eq!(ticks.first(), Some(&1), "the pig thinks: {ticks:?}");
}

#[test]
fn a_held_pig_does_no_ai_step_and_steps_again_in_the_tick_it_is_released() {
    use_threads(1);
    let mut scene = TestScene::new(1, 0, 0, 1);
    default_for_kind(&mut scene.app, EntityType::Pig, watched);
    scene
        .app
        .insert_resource(WorldSeed(42))
        .insert_resource(GameTime(1));
    let pig = one_pig(&mut scene, true);
    for tick in 1..=5 {
        if tick == 4 {
            scene.app.world_mut().entity_mut(pig).remove::<MotionHold>();
        }
        scene.app.world_mut().insert_resource(GameTime(tick));
        scene.step();
    }
    let seen: Vec<(u64, u32)> = seen(&scene, pig)
        .iter()
        .map(|seen| (seen.tick, seen.idle_time))
        .collect();
    assert!(
        seen.first() == Some(&(4, 1))
            && seen.iter().all(|&(tick, idle)| u64::from(idle) == tick - 3),
        "a mob that the motion pass does not step in a tick does no AI step in it, and one that it \
         steps again does its AI step in that same tick: {seen:?}"
    );
}

#[test]
fn the_ai_takes_its_ticks_from_the_game_time() {
    use_threads(1);
    let mut run = Run::starting_at(&[0], 500, watched);
    run.tick(500);
    let ticks: Vec<u64> = (run.struck.iter())
        .flat_map(|&pig| seen(&run.scene, pig))
        .map(|seen| seen.tick)
        .collect();
    assert_eq!(
        ticks,
        [500],
        "the pass of game time 500 has the issue tick 500"
    );
}

#[test]
fn the_ai_reads_the_tick_of_the_hit_record() {
    use_threads(1);
    let mut run = Run::starting_at(&[0], 1, watched);
    for tick in 1..=9 {
        run.tick(tick);
    }
    run.strike();
    for tick in 10..=13 {
        run.tick(tick);
    }
    let damage: Vec<(u64, Option<u64>)> = (run.struck.iter())
        .flat_map(|&pig| seen(&run.scene, pig))
        .map(|seen| (seen.tick, seen.damage_tick))
        .collect();
    assert!(
        damage.iter().any(|&(tick, _)| tick >= 10)
            && damage
                .iter()
                .all(|&(tick, hit)| hit == (tick >= 10).then_some(9)),
        "the damage record of the view has the tick that the hit record holds: {damage:?}"
    );
    let world = run.scene.app.world();
    for &pig in &run.struck {
        let recorded = world
            .get::<HitRecord>(pig)
            .and_then(|record| record.state().last())
            .map(|hit| hit.tick);
        let viewed: Vec<Option<u64>> = seen(&run.scene, pig)
            .iter()
            .filter(|seen| seen.tick >= 10)
            .map(|seen| seen.damage_tick)
            .collect();
        assert!(
            recorded.is_some() && !viewed.is_empty() && viewed.iter().all(|&tick| tick == recorded),
            "after the hit, the view has the last hit tick of the stored hit record: \
             {recorded:?} against {viewed:?}"
        );
    }
}

#[derive(Clone, Copy, Default)]
struct PigSample {
    panicking: bool,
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
                    .get::<MobGoals>(pig)
                    .is_some_and(|goals| goals.is_running(PANIC)),
                position: moving_state(world, pig).map_or(DVec3::ZERO, |state| state.position),
            })
            .collect()
    }

    fn evaluations(&self) -> Vec<Vec<Seen>> {
        (self.struck.iter())
            .map(|&pig| seen(&self.scene, pig))
            .collect()
    }
}

fn assert_each_pig_that_starts_to_panic_moves(
    history: &[Vec<PigSample>],
    evaluations: &[Vec<Seen>],
) {
    let position = |tick: u64, pig: usize| {
        history
            .get(tick as usize)
            .and_then(|samples| samples.get(pig))
            .map_or(DVec3::ZERO, |sample| sample.position.with_y(0.0))
    };
    let mut starts = 0_u32;
    let mut moved = 0_u32;
    for (pig, seen) in evaluations.iter().enumerate() {
        for (index, at) in seen.iter().enumerate() {
            let has_path = seen
                .get(index + 1)
                .is_some_and(|next| next.tick <= HIT_TICK + 4 && next.path == Progress::Running);
            if at.tick > HIT_TICK + 2
                || at.in_panic
                || at.path == Progress::Running
                || at.panic != Some(Panic::Panicking)
                || !at.walk
                || !has_path
            {
                continue;
            }
            starts += 1;
            if position(at.tick - 1, pig) != position(at.tick, pig) {
                moved += 1;
            }
        }
    }
    assert!(
        starts > 300 && moved == starts,
        "the tick that starts the panic applies its path and steers the pig, so each pig that \
         gets its first path moves in that step; {moved} of {starts} moved"
    );
}

#[test]
fn a_hit_pig_panics_and_moves_at_its_next_evaluation_and_calms_down_when_the_record_expires() {
    use_threads(1);
    let order: Vec<u32> = (0..1_000).collect();
    let mut run = Run::starting_at(&order, 1, watched);
    run.scene.app.insert_resource(PathBudget {
        nodes_per_tick: usize::MAX,
    });
    run.all_pigs();
    let pigs = run.struck.len();
    let mut history = vec![run.samples()];
    for tick in 1..=HIT_TICK + 111 {
        run.tick(tick);
        history.push(run.samples());
    }
    assert_each_pig_that_starts_to_panic_moves(&history, &run.evaluations());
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
    for seen in run.evaluations() {
        for (index, pair) in seen.windows(2).enumerate() {
            let [before, at] = pair else {
                continue;
            };
            let followed = before.path == Progress::Running || before.walk;
            if !(HIT_TICK + 1..=HIT_TICK + 38).contains(&at.tick)
                || !at.in_panic
                || at.path == Progress::Running
                || !followed
            {
                continue;
            }
            ends += 1;
            let next = seen.get(index + 2);
            if at.walk && next.is_some_and(|next| next.path == Progress::Running) {
                renewed += 1;
            }
        }
    }
    let renewal = f64::from(renewed) / f64::from(ends);
    assert!(
        ends > 300 && (0.64..=0.74).contains(&renewal),
        "a panic path that ends while the record is fresh gets a new path in the next full \
         evaluation unless all 10 tries of D(5, 4) fail, 1 - (8/9)^10 = 0.69; got {renewed} of \
         {ends} = {renewal}"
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

fn spawn_pig_attributes(entity: EntityCommands) {
    if let Some(bases) = attribute_bases(EntityType::Pig) {
        spawn_attributes(entity, AttributeInstances::new(bases));
    }
}

fn pig_mob() -> Mob {
    Mob {
        looks: MobLooks::default(),
        tags: Vec::new(),
    }
}

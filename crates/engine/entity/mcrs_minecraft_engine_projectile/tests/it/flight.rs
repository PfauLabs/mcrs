use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::collision_table;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_dimension::{CellEntityIds, EntityIdRange, GameRules};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::{Body, BodyStart};
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite};
use mcrs_minecraft_engine_physics_fixtures::{FLOOR, TestScene};
use mcrs_minecraft_engine_projectile::{
    HitState, Launch, Launched, LaunchedBy, Projectile, ProjectileHit, ProjectileHitCheck,
    ProjectileHitClaim, ProjectileOwner, ProjectilePlugin, Struck, projectile_body,
};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_entity_kind::kind::{Arrow, ItemDisplay};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_projectile::{Flight, ProjectileFamily};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_registry_fixtures::{block_tags, test_corpus};
use mcrs_minecraft_replication::{MobReport, ReplicationData, ReportedEntry, SpawnLook};
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

const GROUND: f64 = FLOOR as f64;
const PIG_HALF_WIDTH: f64 = 0.45_f32 as f64;
const HEIGHT: DVec3 = DVec3::new(0.5, GROUND + 0.5, 0.5);

#[derive(Component)]
struct Spared;

#[derive(Resource, Default)]
struct Asked(usize);

#[derive(Resource, Default)]
struct Hits(Vec<ProjectileHit>);

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
enum OnHit {
    Stop,
    Claim,
    Pierce,
    RemoveTarget,
    Turn,
    Keep,
    Deflect,
    Hurl,
    ClaimAndRemove,
    RemoveShots,
    RemoveOwner,
    RemoveShotInCheck,
    RemoveTargetInCheck,
}

fn deny(
    mut check: On<ProjectileHitCheck>,
    on_hit: Res<OnHit>,
    spared: Query<(), With<Spared>>,
    mut asked: ResMut<Asked>,
    mut commands: Commands,
) {
    asked.0 += 1;
    match (*on_hit, target_of(check.hit())) {
        (OnHit::RemoveShotInCheck, _) => commands.entity(check.hit().entity).despawn(),
        (OnHit::RemoveTargetInCheck, Some(target)) => commands.entity(target).despawn(),
        _ => {}
    }
    if target_of(check.hit()).is_some_and(|target| spared.contains(target)) {
        check.event_mut().deny();
    }
}

fn claim(mut claim: On<ProjectileHitClaim>, on_hit: Res<OnHit>, mut commands: Commands) {
    if matches!(*on_hit, OnHit::Claim | OnHit::ClaimAndRemove) {
        assert!(claim.event_mut().claim(), "the first claim succeeds");
        assert!(!claim.event_mut().claim(), "the second claim fails");
    }
    if *on_hit == OnHit::ClaimAndRemove {
        commands.entity(claim.hit().entity).despawn();
    }
}

fn record(
    hit: On<ProjectileHit>,
    on_hit: Res<OnHit>,
    mut projectiles: Query<&mut Projectile>,
    mut hits: ResMut<Hits>,
    mut bodies: MessageWriter<BodyRequest>,
    mut commands: Commands,
) {
    hits.0.push(*hit.event());
    match (*on_hit, target_of(&hit)) {
        (OnHit::Pierce, _) => projectiles
            .get_mut(hit.entity)
            .unwrap()
            .resume(hit.velocity),
        (OnHit::RemoveTarget, Some(target)) => commands.entity(target).despawn(),
        (OnHit::Keep, _) => projectiles.get_mut(hit.entity).unwrap().live_for(20),
        (OnHit::Deflect, _) => projectiles
            .get_mut(hit.entity)
            .unwrap()
            .deflect(hit.velocity.normalize() * -1.0),
        (OnHit::Hurl, _) => {
            let mut projectile = projectiles.get_mut(hit.entity).unwrap();
            projectile.resume(hit.velocity);
            let write = BodyWrite::Velocity(DVec3::Z * 500.0);
            bodies.write(BodyRequest::new(hit.entity, write));
        }
        (OnHit::RemoveShots, _) => {
            let owner = hit.owner.and_then(|owner| owner.entity).unwrap();
            commands.entity(owner).despawn_related::<Launched>();
        }
        (OnHit::RemoveOwner, _) => {
            if let Some(owner) = hit.owner.and_then(|owner| owner.entity) {
                commands.entity(owner).despawn();
            }
        }
        (OnHit::Turn, _) => {
            let write = BodyWrite::Velocity(DVec3::Y);
            bodies.write(BodyRequest::new(hit.entity, write));
        }
        _ => {}
    }
}

fn straight() -> Flight {
    Flight {
        gravity: 0.0,
        air_drag: 1.0,
        ..Flight::ARROW
    }
}

fn straight_throw() -> Flight {
    Flight {
        family: ProjectileFamily::Thrown,
        ..straight()
    }
}

struct Range {
    scene: TestScene,
    next: u64,
}

impl Range {
    fn new() -> Self {
        Self::in_scene(TestScene::new(4, 0, 0, 1))
    }

    fn in_scene(mut scene: TestScene) -> Self {
        scene
            .app
            .add_plugins(EntityMotionReplicationPlugin)
            .init_resource::<Hits>()
            .init_resource::<Asked>()
            .insert_resource(OnHit::Stop)
            .add_observer(deny)
            .add_observer(claim)
            .add_observer(record);
        scene.add_host_plugin(ProjectilePlugin);
        let mut ids = CellEntityIds::default();
        ids.add(EntityIdRange::starting_at(4096).expect("a small range"));
        scene.app.insert_resource(ids);
        Self { scene, next: 1 }
    }

    fn app(&mut self) -> &mut App {
        &mut self.scene.app
    }

    fn pig(&mut self, x: f64) -> Entity {
        self.pig_with_health(x, 10.0)
    }

    fn pig_with_health(&mut self, x: f64, health: f32) -> Entity {
        self.next += 1;
        let body = BodyState {
            position: DVec3::new(x, GROUND, 0.5),
            ..BodyState::default()
        };
        self.scene.spawn_with_health(
            EntityId(self.next),
            EntityUuid::from_u128(u128::from(self.next)),
            BodyStart::new(body),
            EntityType::Pig,
            health,
        )
    }

    fn on_hit(&mut self, on_hit: OnHit) {
        self.app().insert_resource(on_hit);
    }

    fn body(&mut self, entity: Entity) -> BodyState {
        *self.app().world().get::<Body>(entity).unwrap().state()
    }

    fn turn(&mut self, projectile: Entity, velocity: DVec3) {
        let write = BodyWrite::Velocity(velocity);
        let world = self.app().world_mut();
        world.write_message(BodyRequest::new(projectile, write));
    }

    fn step_and_count_forced_moves(&mut self) -> usize {
        self.scene.step();
        self.reports()
            .iter()
            .filter(|report| matches!(report, MobReport::Move(state) if state.bounced))
            .count()
    }

    fn reports(&mut self) -> Vec<MobReport> {
        let deltas = self.app().world_mut().resource_mut::<TileEvents>().take();
        let events = deltas.tiles.into_iter().flat_map(|delta| delta.events);
        events
            .filter_map(|event| match event.event {
                EntityEvent::Spawn(ReplicationData::Mob(report))
                | EntityEvent::Move(ReplicationData::Mob(report))
                | EntityEvent::Data(ReplicationData::Mob(report)) => Some(report),
                _ => None,
            })
            .collect()
    }

    fn player(&mut self, session: u64, x: f64) -> Entity {
        let body = (
            Player,
            EntityUuid::from_u128(1 << 65 | u128::from(session)),
            Owner(PlayerSession(session)),
            Transform::from_xyz(x, GROUND, 0.5),
            PlayerGameMode(GameMode::Survival),
            Pose::Standing,
        );
        self.app().world_mut().spawn(body).id()
    }

    fn launch(&mut self, launch: Launch, owner: Option<Entity>) -> Entity {
        self.next += 1;
        self.launch_as(self.next, launch, owner)
    }

    fn launch_as(&mut self, key: u64, launch: Launch, owner: Option<Entity>) -> Entity {
        let uuid = EntityUuid::from_u128(1 << 64 | u128::from(key));
        let world = self.app().world_mut();
        let arrow = world.spawn((Arrow, projectile_body(uuid, launch).unwrap()));
        let arrow = arrow.id();
        if let Some(owner) = owner {
            world.entity_mut(arrow).insert(LaunchedBy(owner));
        }
        arrow
    }

    fn hits(&mut self) -> Vec<ProjectileHit> {
        std::mem::take(&mut self.app().world_mut().resource_mut::<Hits>().0)
    }

    fn hits_after(&mut self, ticks: u32) -> Vec<ProjectileHit> {
        for _ in 0..ticks {
            self.scene.step();
        }
        self.hits()
    }
}

fn target_of(hit: &ProjectileHit) -> Option<Entity> {
    match hit.struck {
        Struck::Entity(target) => Some(target.entity),
        Struck::Block { .. } => None,
    }
}

#[test]
fn prj_tst_001_a_fast_projectile_hits_the_first_body_of_its_path() {
    for speed in [0.7, 3.0, 25.0, 99.0] {
        let mut range = Range::new();
        let behind = range.pig(20.0);
        let first = range.pig(12.0);
        range.scene.step();
        let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * speed), None);
        let hits = range.hits_after(20);
        assert_eq!(hits.len(), 1, "speed {speed}");
        let hit = hits[0];
        assert_eq!(
            (hit.entity, target_of(&hit), hit.velocity, hit.state()),
            (arrow, Some(first), DVec3::X * speed, HitState::Open),
            "speed {speed}, with the pig {behind} behind"
        );
        let entry = DVec3::new(12.0 - PIG_HALF_WIDTH, HEIGHT.y, HEIGHT.z);
        assert!(
            hit.point.abs_diff_eq(entry, 1.0E-6),
            "{speed}: {}",
            hit.point
        );
    }
}

#[test]
fn prj_tst_001_a_block_before_the_body_takes_the_hit() {
    for speed in [2.0, 90.0] {
        let mut range = Range::new();
        let wall = BlockPos::new(4, FLOOR, 0);
        range
            .scene
            .set_block(wall, TestBlocks::new().stone)
            .unwrap();
        range.pig(8.0);
        range.scene.step();
        range.launch(Launch::new(straight(), HEIGHT, DVec3::X * speed), None);
        let hits = range.hits_after(6);
        let struck: Vec<Struck> = hits.iter().map(|hit| hit.struck).collect();
        let expected = Struck::Block {
            block: wall,
            face: Some(Direction::West),
        };
        assert_eq!(struck, [expected], "speed {speed}");
        let point = DVec3::new(4.0, HEIGHT.y, HEIGHT.z);
        assert!(hits[0].point.abs_diff_eq(point, 1.0E-9), "speed {speed}");
    }
}

#[test]
fn prj_tst_002_a_late_projectile_hits_a_body_that_it_misses_by_a_little() {
    for (speed, late) in [(1.0, true), (6.0, false)] {
        let mut range = Range::new();
        let pig = range.pig(12.0);
        range.scene.step();
        let beside = HEIGHT + DVec3::Z * (PIG_HALF_WIDTH + 0.2);
        range.launch(Launch::new(straight(), beside, DVec3::X * speed), None);
        let hits = range.hits_after(14);
        assert_eq!(
            hits.first().and_then(target_of),
            late.then_some(pig),
            "speed {speed}"
        );
    }
}

#[test]
fn prj_tst_003_a_dying_mob_and_a_spectator_do_not_stop_a_projectile() {
    for flight in [straight(), straight_throw()] {
        let mut range = Range::new();
        let dying = range.pig_with_health(4.0, 0.0);
        assert!(range.app().world().get::<Dying>(dying).is_some());
        let spectator = range.player(2, 7.0);
        let world = range.app().world_mut();
        world
            .entity_mut(spectator)
            .insert(PlayerGameMode(GameMode::Spectator));
        let behind = range.pig(10.0);
        range.scene.step();
        range.launch(Launch::new(flight, HEIGHT, DVec3::X * 2.0), None);
        let hits = range.hits_after(6);
        assert_eq!(
            hits.iter().map(target_of).collect::<Vec<_>>(),
            [Some(behind)],
            "{flight:?}"
        );
    }
}

#[test]
fn prj_tst_004_the_owner_is_safe_until_the_projectile_has_left_it() {
    for flight in [Flight::ARROW, Flight::THROWN] {
        let mut range = Range::new();
        let owner = range.pig(0.5);
        range.scene.step();
        range.launch(Launch::new(flight, HEIGHT, DVec3::Y), Some(owner));
        assert_eq!(range.hits_after(4), [], "{flight:?} starts in its owner");
        let hits = range.hits_after(100);
        assert_eq!(
            hits.iter().map(target_of).collect::<Vec<_>>(),
            [Some(owner)],
            "{flight:?}"
        );
        let key = *range.app().world().get::<EntityUuid>(owner).unwrap();
        assert_eq!(
            hits[0].owner,
            Some(ProjectileOwner {
                entity: Some(owner),
                key,
                player: false,
            })
        );
    }
}

#[test]
fn prj_tst_004_a_snowball_leaves_its_owner_after_the_move_and_an_arrow_before_the_test() {
    for (flight, hit) in [(straight(), false), (straight_throw(), true)] {
        let mut range = Range::new();
        let owner = range.pig(0.5);
        range.scene.step();
        let arrow = range.launch(Launch::new(flight, HEIGHT, DVec3::X * 4.0), Some(owner));
        assert_eq!(range.hits_after(1), [], "{flight:?}");
        range.turn(arrow, DVec3::NEG_X * 4.0);
        let hits = range.hits_after(1);
        assert_eq!(
            hits.first().and_then(target_of),
            hit.then_some(owner),
            "{flight:?}"
        );
    }
}

#[test]
fn prj_lib_002_a_claimed_hit_stops_the_projectile_once_until_its_lifetime_ends() {
    let mut range = Range::new();
    range.on_hit(OnHit::Claim);
    range.pig(4.0);
    range.scene.step();
    let launch = Launch {
        lifetime: 10,
        ..Launch::new(straight(), HEIGHT, DVec3::X * 2.0)
    };
    let arrow = range.launch(launch, None);
    let hits = range.hits_after(9);
    assert_eq!(
        hits.iter().map(ProjectileHit::state).collect::<Vec<_>>(),
        [HitState::Claimed]
    );
    let world = range.app().world();
    assert_eq!(
        world.get::<Body>(arrow).unwrap().state().position,
        hits[0].point
    );
    assert!(world.get::<Projectile>(arrow).unwrap().is_stopped());
    assert_eq!(range.hits_after(1), []);
    assert!(range.app().world().get_entity(arrow).is_err());
}

#[test]
fn prj_lib_002_a_claimer_that_removes_the_projectile_leaves_the_report_to_others() {
    let mut range = Range::new();
    range.on_hit(OnHit::ClaimAndRemove);
    let pig = range.pig(4.0);
    range.scene.step();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 6.0), None);
    let hits = range.hits_after(1);
    let reported: Vec<_> = hits
        .iter()
        .map(|hit| (hit.entity, target_of(hit), hit.state()))
        .collect();
    assert_eq!(reported, [(arrow, Some(pig), HitState::Claimed)]);
    assert!(range.app().world().get_entity(arrow).is_err());
}

#[test]
fn prj_lib_002_a_check_that_removes_a_side_of_the_hit_ends_it() {
    for on_hit in [OnHit::RemoveShotInCheck, OnHit::RemoveTargetInCheck] {
        let mut range = Range::new();
        range.on_hit(on_hit);
        range.pig(4.0);
        range.scene.step();
        let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 6.0), None);
        assert_eq!(range.hits_after(1), [], "{on_hit:?}");
        let end = range.app().world().get::<Body>(arrow);
        let end = end.map(|body| body.state().position);
        let flies_on = on_hit == OnHit::RemoveTargetInCheck;
        assert_eq!(end, flies_on.then_some(HEIGHT + DVec3::X * 6.0));
    }
}

#[test]
fn prj_lib_002_a_resumed_projectile_flies_with_the_velocity_that_it_gets() {
    let mut range = Range::new();
    range.pig(4.0);
    range.scene.step();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 2.0), None);
    let point = range.hits_after(4)[0].point;
    let mut projectiles = range.app().world_mut().query::<&mut Projectile>();
    let world = range.app().world_mut();
    let mut projectile = projectiles.get_mut(world, arrow).unwrap();
    projectile.resume(DVec3::splat(f64::NAN));
    assert!(projectile.is_stopped());
    projectile.resume(DVec3::Y * 0.5);
    assert_eq!(range.hits_after(3), []);
    let position = range.body(arrow).position;
    assert!(position.abs_diff_eq(point + DVec3::Y * 1.5, 1.0E-9));
}

#[test]
fn prj_lib_002_a_denied_hit_lets_the_projectile_fly_on_in_the_same_tick() {
    let wall = BlockPos::new(8, FLOOR, 0);
    for flight in [straight(), straight_throw()] {
        for (spared, second_pig, end) in [
            (2, true, HEIGHT + DVec3::X * 6.0),
            (1, true, HEIGHT.with_x(5.0 - PIG_HALF_WIDTH)),
            (1, false, HEIGHT + DVec3::X * 6.0),
        ] {
            let mut range = Range::new();
            range
                .scene
                .set_block(wall, TestBlocks::new().stone)
                .unwrap();
            let pigs = [3.0, 5.0].map(|x| range.pig(x));
            let world = range.app().world_mut();
            for &pig in &pigs[..spared] {
                world.entity_mut(pig).insert(Spared);
            }
            if !second_pig {
                world.despawn(pigs[1]);
            }
            range.scene.step();
            let arrow = range.launch(Launch::new(flight, HEIGHT, DVec3::X * 6.0), None);
            let hits = range.hits_after(1);
            let struck = (spared == 1 && second_pig).then_some(pigs[1]);
            let case = (flight.family, spared, second_pig);
            assert_eq!(hits.first().and_then(target_of), struck, "{case:?}");
            let body = range.body(arrow);
            assert!(body.position.abs_diff_eq(end, 1.0E-6), "{case:?}: {body:?}");
            let asked = std::mem::take(&mut range.app().world_mut().resource_mut::<Asked>().0);
            assert_eq!(asked, if second_pig { 2 } else { 1 }, "{case:?}");
            if struck.is_some() {
                continue;
            }
            assert_eq!(body.velocity, DVec3::X * 6.0, "{case:?}");
            let hits = range.hits_after(1);
            assert!(matches!(hits[..], [hit] if matches!(hit.struck, Struck::Block { .. })));
            assert_eq!(
                range.app().world().resource::<Asked>().0,
                0,
                "a block has no check"
            );
        }
    }
}

#[test]
fn prj_lib_002_a_denied_hit_ends_at_the_block_behind_the_body() {
    let mut range = Range::new();
    let wall = BlockPos::new(8, FLOOR, 0);
    range
        .scene
        .set_block(wall, TestBlocks::new().stone)
        .unwrap();
    let pig = range.pig(3.0);
    range.app().world_mut().entity_mut(pig).insert(Spared);
    range.scene.step();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 20.0), None);
    let hits = range.hits_after(1);
    let block = Struck::Block {
        block: wall,
        face: Some(Direction::West),
    };
    assert_eq!(
        hits.iter().map(|hit| hit.struck).collect::<Vec<_>>(),
        [block]
    );
    let body = range.body(arrow);
    assert_eq!(body.velocity, DVec3::ZERO);
    assert!((body.position.x - 7.95).abs() < 1.0E-6, "{body:?}");
}

#[test]
fn prj_lib_004_a_lifetime_of_n_ticks_is_n_flights() {
    for lifetime in [0, 1, 3] {
        let mut range = Range::new();
        let launch = Launch {
            lifetime,
            ..Launch::new(straight(), HEIGHT, DVec3::X * 2.0)
        };
        let arrow = range.launch(launch, None);
        for flights in 1..lifetime {
            range.scene.step();
            let position = range.body(arrow).position;
            let expected = HEIGHT + DVec3::X * 2.0 * f64::from(flights);
            assert!(
                position.abs_diff_eq(expected, 1.0E-9),
                "{lifetime}: {position}"
            );
        }
        range.scene.step();
        assert!(range.app().world().get_entity(arrow).is_err(), "{lifetime}");
    }
}

#[test]
fn prj_lib_004_the_last_flight_still_hits() {
    for on_hit in [OnHit::Stop, OnHit::Keep] {
        let mut range = Range::new();
        range.on_hit(on_hit);
        let pig = range.pig(4.0);
        range.scene.step();
        let launch = Launch {
            lifetime: 1,
            ..Launch::new(straight(), HEIGHT, DVec3::X * 6.0)
        };
        let arrow = range.launch(launch, None);
        assert_eq!(range.hits_after(1).first().and_then(target_of), Some(pig));
        let stays = range.app().world().get_entity(arrow).is_ok();
        assert_eq!(stays, on_hit == OnHit::Keep);
    }
}

#[test]
fn prj_lib_003_a_piercing_projectile_hits_each_touching_body_once() {
    let mut range = Range::new();
    range.on_hit(OnHit::Pierce);
    let pigs = [4.0, 4.9, 5.0].map(|x| range.pig(x));
    range.scene.step();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 2.0), None);
    let hits = range.hits_after(20);
    assert_eq!(
        hits.iter().map(target_of).collect::<Vec<_>>(),
        pigs.map(Some)
    );
    assert!(range.body(arrow).position.x > 20.0);
}

#[test]
fn prj_lib_005_a_launch_outside_the_numbers_of_the_world_gives_no_projectile() {
    let uuid = EntityUuid::from_u128(1);
    for (position, velocity, launched) in [
        (HEIGHT, DVec3::X, true),
        (HEIGHT, DVec3::new(0.0, f64::NAN, 0.0), false),
        (HEIGHT, DVec3::new(0.0, 0.0, f64::INFINITY), false),
        (DVec3::new(f64::NAN, 0.0, 0.0), DVec3::X, false),
        (DVec3::new(0.0, f64::NEG_INFINITY, 0.0), DVec3::X, false),
        (DVec3::new(0.0, 0.0, 3.1E7), DVec3::X, false),
    ] {
        let launch = Launch::new(Flight::ARROW, position, velocity);
        assert_eq!(
            projectile_body(uuid, launch).is_some(),
            launched,
            "{launch:?}"
        );
    }
    let arrow = Flight::ARROW;
    for flight in [
        Flight {
            gravity: f64::NAN,
            ..arrow
        },
        Flight {
            gravity: 1.0E300,
            ..arrow
        },
        Flight {
            air_drag: f32::INFINITY,
            ..arrow
        },
        Flight {
            water_drag: f32::NAN,
            ..arrow
        },
    ] {
        let launch = Launch::new(flight, HEIGHT, DVec3::X);
        assert!(projectile_body(uuid, launch).is_none(), "{flight:?}");
    }
}

#[test]
fn prj_lib_005_a_new_start_moves_at_most_100_blocks_in_a_tick() {
    let mut range = Range::new();
    range.on_hit(OnHit::Claim);
    let owner = range.pig(-0.4);
    range.pig(1.2);
    range.scene.step();
    let start = Launch::new(straight(), HEIGHT, DVec3::X * 0.5);
    let arrow = range.launch(start, Some(owner));
    assert_eq!(range.hits_after(1).len(), 1);
    let from = range.body(arrow).position;
    let world = range.app().world_mut();
    let mut projectile = world.get_mut::<Projectile>(arrow).unwrap();
    projectile.resume(DVec3::new(1.0E7, 0.0, 1.0E7));
    range.scene.step();
    let moved = range.body(arrow).position.distance(from);
    assert!((moved - 100.0).abs() < 1.0E-6, "{moved}");
}

#[test]
fn prj_flt_001_the_drag_of_water_comes_before_the_owner_check() {
    let blocks = &test_corpus().0;
    let table = collision_table(blocks, block_tags().unwrap());
    let mut scene = TestScene::empty(Tables::new(table));
    scene.app.insert_resource(blocks.clone());
    let water = blocks.default_state_of(Block::Water.id());
    for y in -1..=1 {
        for x in -1..=3 {
            for z in -1..=0 {
                scene.load_section(SectionPos::new(x, y, z), water);
            }
        }
    }
    let mut range = Range::in_scene(scene);
    let owner = range.player(1, 20.0);
    range.scene.step();
    let middle = DVec3::new(20.0, HEIGHT.y, HEIGHT.z);
    let launch = Launch::new(Flight::ARROW, middle, DVec3::X * 0.1);
    let arrow = range.launch(launch, Some(owner));
    assert_eq!(range.hits_after(1), []);
    let away = BodyWrite::Position(middle - DVec3::X * 12.0);
    range
        .app()
        .world_mut()
        .write_message(BodyRequest::new(arrow, away));
    range.turn(arrow, DVec3::X * 15.0);
    let hits = range.hits_after(1);
    assert_eq!(hits.first().and_then(target_of), Some(owner));
}

#[test]
fn prj_flt_002_and_blk_001_only_an_arrow_moves_back_from_the_face_of_a_block() {
    let wall = BlockPos::new(4, FLOOR, 0);
    let inside = HEIGHT + DVec3::X * 4.0;
    let on_face = HEIGHT.with_x(4.0);
    for (flight, start, expected) in [
        (straight(), HEIGHT, on_face - DVec3::X * f64::from(0.05_f32)),
        (straight_throw(), HEIGHT, on_face),
        (straight(), inside, inside),
        (straight_throw(), inside, inside),
    ] {
        let mut range = Range::new();
        range
            .scene
            .set_block(wall, TestBlocks::new().stone)
            .unwrap();
        range.scene.step();
        let arrow = range.launch(Launch::new(flight, start, DVec3::X * 3.0), None);
        assert_eq!(range.hits_after(3).len(), 1, "{flight:?} from {start}");
        let position = range.body(arrow).position;
        assert!(position.abs_diff_eq(expected, 1.0E-9), "{position}");
        if start == HEIGHT {
            let world = range.app().world_mut();
            let mut projectile = world.get_mut::<Projectile>(arrow).unwrap();
            projectile.resume(DVec3::NEG_X * 0.5);
            assert_eq!(range.hits_after(3), [], "{flight:?} flies back");
        }
    }
}

#[test]
fn prj_blk_001_an_arrow_in_its_own_block_stops_before_it_turns_or_hits() {
    let wall = BlockPos::new(4, FLOOR, 0);
    for (x, along) in [(4.5, 1.0), (4.0, -1.0)] {
        let mut range = Range::new();
        range
            .scene
            .set_block(wall, TestBlocks::new().stone)
            .unwrap();
        range.pig(x);
        range.scene.step();
        let start = Launch::new(straight(), HEIGHT.with_x(x), DVec3::Z * 0.1);
        let arrow = range.launch(start, None);
        range.turn(arrow, DVec3::X * along);
        let hits = range.hits_after(1);
        let struck: Vec<Struck> = hits.iter().map(|hit| hit.struck).collect();
        let block = Struck::Block {
            block: wall,
            face: None,
        };
        assert_eq!(struck, [block], "from {x}");
        assert_eq!(range.body(arrow).position, HEIGHT.with_x(x));
        assert_eq!(range.scene.orientation(arrow).unwrap().yaw, 0.0);
    }
}

#[test]
fn prj_tst_003_pvp_off_stops_only_the_arrows_of_a_player() {
    for (flight, struck) in [(straight(), false), (straight_throw(), true)] {
        let mut range = Range::new();
        let mut rules = GameRules::default();
        rules.set(GameRule::Pvp, 0);
        range.app().insert_resource(rules);
        let owner = range.player(1, -8.0);
        let target = range.player(2, 8.0);
        range.scene.step();
        range.launch(Launch::new(flight, HEIGHT, DVec3::X * 2.0), Some(owner));
        let hits = range.hits_after(8);
        assert_eq!(
            hits.first().and_then(target_of),
            struck.then_some(target),
            "{flight:?}"
        );
    }
}

#[test]
fn prj_lib_006_a_projectile_waits_at_a_chunk_that_is_not_loaded() {
    let mut range = Range::new();
    let start = HEIGHT + DVec3::X * 124.0;
    let arrow = range.launch(Launch::new(straight(), start, DVec3::X * 2.0), None);
    assert_eq!(range.hits_after(6), []);
    range.turn(arrow, DVec3::NAN);
    assert_eq!(range.hits_after(1), []);
    let waiting = range.body(arrow);
    assert!((waiting.position.x - 128.0).abs() < 1.0E-6, "{waiting:?}");
    assert_eq!(waiting.velocity, DVec3::X * 2.0);
    for y in -1..=1 {
        let section = SectionPos::new(8, y, 0);
        range.scene.load_section(section, BlockStateId::AIR);
    }
    assert_eq!(range.hits_after(3), []);
    let moved = range.body(arrow);
    assert!((moved.position.x - 134.0).abs() < 1.0E-6, "{moved:?}");
    assert_eq!(moved.velocity, DVec3::X * 2.0);
}

#[test]
fn prj_lib_007_a_projectile_keeps_the_key_of_an_owner_that_has_left() {
    for (pvp, struck) in [(1, true), (0, false)] {
        let mut range = Range::new();
        let mut rules = GameRules::default();
        rules.set(GameRule::Pvp, pvp);
        range.app().insert_resource(rules);
        let owner = range.player(1, -8.0);
        let target = range.player(2, 8.0);
        range.scene.step();
        range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 2.0), Some(owner));
        range.scene.step();
        let key = *range.app().world().get::<EntityUuid>(owner).unwrap();
        range.app().world_mut().despawn(owner);
        let hits = range.hits_after(8);
        let seen: Vec<_> = hits.iter().map(|hit| (target_of(hit), hit.owner)).collect();
        let left = ProjectileOwner {
            entity: None,
            key,
            player: true,
        };
        let expected: Vec<_> = struck
            .then_some((Some(target), Some(left)))
            .into_iter()
            .collect();
        assert_eq!(seen, expected, "pvp {pvp}");
    }
}

#[test]
fn prj_lib_008_the_hits_of_a_tick_apply_by_key_and_skip_a_removed_target() {
    for (on_hit, reported) in [(OnHit::Stop, 2), (OnHit::RemoveTarget, 1)] {
        let mut range = Range::new();
        range.on_hit(on_hit);
        range.pig(4.0);
        range.scene.step();
        let launch = Launch::new(straight(), HEIGHT, DVec3::X * 2.0);
        let later = range.launch_as(9, launch, None);
        let earlier = range.launch_as(8, launch, None);
        let hits = range.hits_after(8);
        let order: Vec<Entity> = hits.iter().map(|hit| hit.entity).collect();
        assert_eq!(order, [earlier, later][..reported], "{on_hit:?}");
        let flies_on = range.body(later).position.x > 10.0;
        assert_eq!(flies_on, on_hit == OnHit::RemoveTarget);
    }
}

#[test]
fn prj_lib_008_an_earlier_hit_can_remove_the_later_projectile_or_its_owner() {
    for (on_hit, owners) in [
        (OnHit::RemoveShots, vec![true]),
        (OnHit::RemoveOwner, vec![true, false]),
    ] {
        let mut range = Range::new();
        range.on_hit(on_hit);
        let owner = range.pig(-6.0);
        range.pig(4.0);
        range.scene.step();
        let launch = Launch::new(straight(), HEIGHT, DVec3::X * 6.0);
        for key in [8, 9] {
            range.launch_as(key, launch, Some(owner));
        }
        let hits = range.hits_after(1);
        let named = |hit: &ProjectileHit| hit.owner.is_some_and(|owner| owner.entity.is_some());
        assert_eq!(hits.iter().map(named).collect::<Vec<_>>(), owners);
        let asked = range.app().world().resource::<Asked>().0;
        assert_eq!(asked, owners.len(), "{on_hit:?}");
    }
}

#[test]
fn prj_lib_005_the_viewers_get_no_velocity_above_the_limit() {
    let mut range = Range::new();
    range.on_hit(OnHit::Hurl);
    range.pig(4.0);
    range.scene.step();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 6.0), None);
    assert_eq!(range.hits_after(1).len(), 1);
    assert_eq!(range.body(arrow).velocity, DVec3::Z * Flight::MAX_SPEED);
}

#[test]
fn prj_lib_009_a_denied_hit_sends_no_new_velocity() {
    let mut range = Range::new();
    let friend = range.pig(4.0);
    range.app().world_mut().entity_mut(friend).insert(Spared);
    range.scene.step();
    range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 0.5), None);
    let _ = range.step_and_count_forced_moves();
    for _ in 0..12 {
        assert_eq!(range.step_and_count_forced_moves(), 0);
    }
    assert_eq!(range.app().world().resource::<Asked>().0, 1);
}

#[test]
fn prj_lib_009_a_new_velocity_reaches_the_viewers_in_the_next_tick() {
    let mut range = Range::new();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 0.5), None);
    let _ = range.step_and_count_forced_moves();
    assert_eq!(range.step_and_count_forced_moves(), 0);
    range.turn(arrow, DVec3::Z * 0.5);
    assert_eq!(range.step_and_count_forced_moves(), 1);
    assert_eq!(range.step_and_count_forced_moves(), 0);

    let wall = BlockPos::new(1, FLOOR, 3);
    range
        .scene
        .set_block(wall, TestBlocks::new().stone)
        .unwrap();
    while !range
        .app()
        .world()
        .get::<Projectile>(arrow)
        .unwrap()
        .is_stopped()
    {
        range.scene.step();
    }
    let _ = range.reports();
    let world = range.app().world_mut();
    let mut projectile = world.get_mut::<Projectile>(arrow).unwrap();
    projectile.resume(DVec3::ZERO);
    assert_eq!(range.step_and_count_forced_moves(), 1);
    assert_eq!(range.step_and_count_forced_moves(), 0);
}

#[test]
fn prj_lib_009_a_written_velocity_wins_over_the_velocity_of_a_resume() {
    let along = |x| DVec3::new(x, 0.0, 0.0);
    for (while_stopped, with_resume, expected) in [
        (None, None, DVec3::Y),
        (Some(along(-1.0)), None, DVec3::Y),
        (Some(DVec3::NAN), None, DVec3::Y),
        (Some(along(-1.0)), Some(along(-1.0)), along(-1.0)),
        (None, Some(along(-1.0)), along(-1.0)),
        (None, Some(DVec3::NAN), DVec3::Y),
    ] {
        let mut range = Range::new();
        range.pig(4.0);
        range.scene.step();
        let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 2.0), None);
        let point = range.hits_after(3)[0].point;
        if let Some(velocity) = while_stopped {
            range.turn(arrow, velocity);
            let _ = range.hits_after(2);
            assert_eq!(range.body(arrow).velocity, DVec3::ZERO, "{velocity}");
        }
        let world = range.app().world_mut();
        world.get_mut::<Projectile>(arrow).unwrap().resume(DVec3::Y);
        if let Some(velocity) = with_resume {
            range.turn(arrow, velocity);
        }
        range.scene.step();
        let body = range.body(arrow);
        let case = (while_stopped, with_resume);
        assert_eq!(body.velocity, expected, "{case:?}");
        assert!(
            body.position.abs_diff_eq(point + expected, 1.0E-9),
            "{case:?}"
        );
    }
}

#[test]
fn prj_lib_009_a_velocity_written_in_the_tick_of_the_hit_has_no_effect() {
    let mut range = Range::new();
    range.on_hit(OnHit::Turn);
    range.pig(4.0);
    range.scene.step();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 4.0), None);
    let point = range.hits_after(1)[0].point;
    assert_eq!(range.body(arrow).velocity, DVec3::ZERO);
    let _ = range.hits_after(2);
    assert_eq!(range.body(arrow).position, point);
}

#[test]
fn prj_lib_005_a_projectile_in_flight_ignores_a_velocity_that_is_no_number() {
    let mut range = Range::new();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X), None);
    range.scene.step();
    range.turn(arrow, DVec3::NAN);
    let _ = range.hits_after(2);
    let body = range.body(arrow);
    assert_eq!(body.velocity, DVec3::X);
    assert!(body.position.abs_diff_eq(HEIGHT + DVec3::X * 3.0, 1.0E-9));
}

#[test]
fn prj_flt_001_water_slows_an_arrow_from_the_tick_after_it_enters() {
    let blocks = &test_corpus().0;
    let table = collision_table(blocks, block_tags().unwrap());
    let mut scene = TestScene::empty(Tables::new(table));
    scene.app.insert_resource(blocks.clone());
    let water = blocks.default_state_of(Block::Water.id());
    for y in -1..=1 {
        for x in -1..=0 {
            for z in -1..=0 {
                scene.load_section(SectionPos::new(x, y, z), water);
            }
        }
    }
    let mut range = Range::in_scene(scene);
    let middle = DVec3::new(2.0, 8.0, 8.0);
    let arrow = range.launch(Launch::new(Flight::ARROW, middle, DVec3::X), None);
    for speed in [0.99, 0.99 * 0.6, 0.99 * 0.6 * 0.6] {
        range.scene.step();
        let velocity = range.body(arrow).velocity;
        assert!((velocity.x - speed).abs() < 1.0E-6, "{velocity} {speed}");
    }
}

#[test]
fn prj_flt_001_a_bounce_uses_the_water_state_of_the_tick_of_the_hit() {
    let blocks = &test_corpus().0;
    let water = blocks.default_state_of(Block::Water.id());
    let drag = f64::from(Flight::ARROW.air_drag);
    for (name, from, velocity, target, flights, bounced) in [
        ("from air into water", 19.0, -6.0, 14.0, 1, drag),
        ("from water into air", 2.0, 11.0, 18.0, 2, -1.0),
    ] {
        let table = collision_table(blocks, block_tags().unwrap());
        let mut scene = TestScene::empty(Tables::new(table));
        scene.app.insert_resource(blocks.clone());
        for y in -1..=1 {
            for x in -1..=2 {
                for z in -1..=0 {
                    let block = if x < 1 { water } else { BlockStateId::AIR };
                    scene.load_section(SectionPos::new(x, y, z), block);
                }
            }
        }
        let mut range = Range::in_scene(scene);
        range.on_hit(OnHit::Deflect);
        range.pig(target);
        range.scene.step();
        let launch = Launch::new(
            Flight {
                gravity: 0.0,
                ..Flight::ARROW
            },
            HEIGHT.with_x(from),
            DVec3::X * velocity,
        );
        let arrow = range.launch(launch, None);
        let hits = range.hits_after(flights);
        let [hit] = hits[..] else {
            panic!("{name}: {hits:?}");
        };
        range.scene.step();
        let moved = range.body(arrow).position - hit.point;
        assert!((moved.x - bounced).abs() < 1.0E-6, "{name}: {moved}");
    }
}

#[test]
fn prj_flt_006_the_rotation_turns_to_a_new_velocity_by_a_fifth() {
    let mut range = Range::new();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X), None);
    let yaw = |range: &Range| range.scene.orientation(arrow).unwrap().yaw;
    range.scene.step();
    assert!((yaw(&range) - 90.0).abs() < 1.0E-3);
    range.turn(arrow, DVec3::Z);
    range.scene.step();
    assert!((yaw(&range) - 72.0).abs() < 1.0E-3);
}

#[test]
fn prj_lib_004_the_owner_removes_what_it_launched() {
    let mut range = Range::new();
    let owner = range.pig(0.5);
    let flying = Launch::new(straight(), HEIGHT + DVec3::Y * 5.0, DVec3::X * 0.1);
    let arrows = [
        range.launch(flying, Some(owner)),
        range.launch(flying, Some(owner)),
    ];
    let other = range.launch(flying, None);
    range.scene.step();
    range
        .app()
        .world_mut()
        .entity_mut(owner)
        .despawn_related::<Launched>();
    let world = range.app().world();
    assert!(arrows.iter().all(|&arrow| world.get_entity(arrow).is_err()));
    assert!(world.get_entity(other).is_ok());
}

#[test]
fn prj_net_001_the_viewers_get_the_spawn_with_the_owner_and_the_stop() {
    let weightless = ReportedEntry {
        entry: MetadataEntry {
            index: 5,
            value: MetaDataValue::Boolean(true),
        },
        restart: false,
    };
    let falling = Flight {
        gravity: 0.01,
        ..straight()
    };
    for (flight, entries) in [(straight(), vec![weightless]), (falling, vec![])] {
        let mut range = Range::new();
        let owner = range.pig(0.5);
        range.pig(6.0);
        range.scene.step();
        let _ = range.reports();
        range.launch(Launch::new(flight, HEIGHT, DVec3::X * 3.0), Some(owner));
        let mut spawns = Vec::new();
        let mut stops = 0;
        for _ in 0..4 {
            range.scene.step();
            for report in range.reports() {
                match report {
                    MobReport::Spawn(spawn) => {
                        spawns.push((spawn.entity_type, spawn.look, spawn.entries));
                    }
                    MobReport::Move(state) if state.bounced => stops += 1,
                    _ => {}
                }
            }
        }
        let look = SpawnLook::Custom { data: 2 };
        assert_eq!(spawns, [(EntityType::Arrow, look, entries)]);
        assert_eq!(stops, 1);
    }
}

#[test]
fn prj_lib_001_each_new_launch_of_an_entity_shows_its_own_gravity() {
    let mut range = Range::new();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::ZERO), None);
    let mut shown = Vec::new();
    for gravity in [0.0, 0.01, 0.0] {
        let flight = Flight {
            gravity,
            ..straight()
        };
        let body = projectile_body(
            EntityUuid::from_u128(1 << 64),
            Launch::new(flight, HEIGHT, DVec3::ZERO),
        );
        let world = range.app().world_mut();
        world.entity_mut(arrow).insert(body.unwrap());
        range.scene.step();
        for report in range.reports() {
            let entries = match report {
                MobReport::Spawn(spawn) => spawn.entries,
                MobReport::Entries(entries) => entries,
                _ => continue,
            };
            shown.extend(entries.into_iter().filter_map(|shown| {
                match (shown.entry.index, shown.entry.value) {
                    (5, MetaDataValue::Boolean(weightless)) => Some(weightless),
                    _ => None,
                }
            }));
        }
    }
    assert_eq!(shown, [true, false, true]);
}

#[test]
fn prj_lib_001_an_item_display_carries_a_projectile() {
    let mut range = Range::new();
    let pig = range.pig(6.0);
    range.scene.step();
    let _ = range.reports();
    let launch = Launch::new(straight(), HEIGHT, DVec3::X * 2.0);
    let body = projectile_body(EntityUuid::from_u128(1 << 64), launch).unwrap();
    range.app().world_mut().spawn((ItemDisplay, body));
    let hits = range.hits_after(4);
    assert_eq!(hits.first().and_then(target_of), Some(pig));
    let shown = range.reports().iter().any(
        |report| matches!(report, MobReport::Spawn(spawn) if spawn.entity_type == EntityType::ItemDisplay),
    );
    assert!(shown);
}

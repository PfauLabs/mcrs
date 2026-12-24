use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_dimension::{CellEntityIds, EntityIdRange, GameRules};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::{Body, BodyStart};
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite};
use mcrs_minecraft_engine_physics_fixtures::{FLOOR, TestScene};
use mcrs_minecraft_engine_projectile::{
    HitState, Launch, Launched, LaunchedBy, Projectile, ProjectileHit, ProjectileHitCheck,
    ProjectilePlugin, Struck, projectile_body,
};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_entity_kind::kind::Arrow;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_projectile::Flight;
use mcrs_minecraft_replication::{MobReport, ReplicationData, SpawnLook};
use mcrs_voxel::BlockPos;

const GROUND: f64 = FLOOR as f64;
const PIG_HALF_WIDTH: f64 = 0.45_f32 as f64;
const HEIGHT: DVec3 = DVec3::new(0.5, GROUND + 0.5, 0.5);

#[derive(Resource, Default)]
struct Hits(Vec<ProjectileHit>);

#[derive(Resource)]
struct Claims;

fn claim(mut check: On<ProjectileHitCheck>, claims: Option<Res<Claims>>) {
    if claims.is_some() {
        assert!(check.event_mut().claim(), "the first claim succeeds");
        assert!(!check.event_mut().claim(), "the second claim fails");
    }
}

fn record(hit: On<ProjectileHit>, mut hits: ResMut<Hits>) {
    hits.0.push(*hit.event());
}

fn straight() -> Flight {
    Flight {
        gravity: 0.0,
        air_drag: 1.0,
        ..Flight::ARROW
    }
}

struct Range {
    scene: TestScene,
    next: u64,
}

impl Range {
    fn new() -> Self {
        let mut scene = TestScene::new(4, 0, 0, 1);
        scene
            .app
            .add_plugins((EntityMotionReplicationPlugin, ProjectilePlugin))
            .init_resource::<Hits>()
            .add_observer(claim)
            .add_observer(record);
        let mut ids = CellEntityIds::default();
        ids.add(EntityIdRange::starting_at(4096).expect("a small range"));
        scene.app.insert_resource(ids);
        Self { scene, next: 1 }
    }

    fn app(&mut self) -> &mut App {
        &mut self.scene.app
    }

    fn pig(&mut self, x: f64) -> Entity {
        self.next += 1;
        let body = BodyState {
            position: DVec3::new(x, GROUND, 0.5),
            ..BodyState::default()
        };
        self.scene.spawn(
            EntityId(self.next),
            EntityUuid::from_u128(u128::from(self.next)),
            BodyStart::new(body),
            EntityType::Pig,
        )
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
        let uuid = EntityUuid::from_u128(1 << 64 | u128::from(self.next));
        let world = self.app().world_mut();
        let arrow = world.spawn((Arrow, projectile_body(uuid, launch)));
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
    let mut range = Range::new();
    range.pig(0.5);
    let below = DVec3::new(0.5, GROUND + 20.0, 5.5);
    range.scene.step();
    range.launch(Launch::new(straight(), below, DVec3::NEG_Y * 90.0), None);
    let hits = range.hits_after(3);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].struck,
        Struck::Block {
            block: BlockPos::new(0, FLOOR - 1, 5),
            face: Some(Direction::Up),
        }
    );
    assert!(
        hits[0]
            .point
            .abs_diff_eq(DVec3::new(0.5, GROUND, 5.5), 1.0E-9)
    );
}

#[test]
fn prj_tst_004_the_owner_is_safe_until_the_projectile_has_left_it() {
    let mut range = Range::new();
    let owner = range.pig(0.5);
    range.scene.step();
    let up = Launch::new(Flight::ARROW, HEIGHT, DVec3::Y);
    range.launch(up, Some(owner));
    assert_eq!(range.hits_after(4), [], "the arrow starts inside its owner");
    let hits = range.hits_after(80);
    assert_eq!(
        hits.iter().map(target_of).collect::<Vec<_>>(),
        [Some(owner)]
    );
    assert_eq!(hits[0].owner, Some(owner));
}

#[test]
fn prj_lib_002_a_claimed_hit_stops_the_projectile_once_until_its_lifetime_ends() {
    let mut range = Range::new();
    range.app().insert_resource(Claims);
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
fn prj_lib_003_a_resumed_projectile_does_not_hit_the_same_body_again() {
    let mut range = Range::new();
    range.pig(4.0);
    let second = range.pig(8.0);
    range.scene.step();
    let arrow = range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 2.0), None);
    assert_eq!(range.hits_after(4).len(), 1);
    let world = range.app().world_mut();
    world.get_mut::<Projectile>(arrow).unwrap().resume();
    world.write_message(BodyRequest::new(arrow, BodyWrite::Velocity(DVec3::X * 2.0)));
    let hits = range.hits_after(4);
    assert_eq!(
        hits.iter().map(target_of).collect::<Vec<_>>(),
        [Some(second)]
    );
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
fn prj_tst_003_an_arrow_of_a_player_passes_a_player_while_pvp_is_off() {
    for (pvp, hit) in [(1, true), (0, false)] {
        let mut range = Range::new();
        let mut rules = GameRules::default();
        rules.set(GameRule::Pvp, pvp);
        range.app().insert_resource(rules);
        let owner = range.player(1, -8.0);
        let target = range.player(2, 4.0);
        range.scene.step();
        range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 2.0), Some(owner));
        let hits = range.hits_after(6);
        assert_eq!(
            hits.first().and_then(target_of),
            hit.then_some(target),
            "pvp {pvp}"
        );
    }
}

#[test]
fn prj_net_001_the_viewers_get_the_spawn_with_the_owner_and_the_stop() {
    let mut range = Range::new();
    let owner = range.pig(0.5);
    range.pig(6.0);
    range.scene.step();
    let _ = range.app().world_mut().resource_mut::<TileEvents>().take();
    range.launch(Launch::new(straight(), HEIGHT, DVec3::X * 3.0), Some(owner));
    let mut looks = Vec::new();
    let mut stops = 0;
    for _ in 0..4 {
        range.scene.step();
        let deltas = range.app().world_mut().resource_mut::<TileEvents>().take();
        for event in deltas.tiles.into_iter().flat_map(|delta| delta.events) {
            match event.event {
                EntityEvent::Spawn(ReplicationData::Mob(MobReport::Spawn(spawn)))
                    if spawn.entity_type == EntityType::Arrow =>
                {
                    looks.push((spawn.look, spawn.state.velocity));
                }
                EntityEvent::Move(ReplicationData::Mob(MobReport::Move(state)))
                    if state.bounced =>
                {
                    stops += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!(looks, [(SpawnLook::Custom { data: 2 }, DVec3::X * 3.0)]);
    assert_eq!(stops, 1);
}

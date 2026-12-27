use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemParam;
use bevy_ecs::system::SystemParamItem;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::PushRules;
use mcrs_minecraft_body_grid::TileBodies;
use mcrs_minecraft_body_grid::grid_row;
use mcrs_minecraft_body_grid::pushable_flags;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_damage::DamagePlugin;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::Climbing;
use mcrs_minecraft_engine_entity_motion::BlockPass;
use mcrs_minecraft_engine_entity_motion::BlockSource;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::CrowdCandidates;
use mcrs_minecraft_engine_entity_motion::Crowding;
use mcrs_minecraft_engine_entity_motion::Expired;
use mcrs_minecraft_engine_entity_motion::Expiry;
use mcrs_minecraft_engine_entity_motion::ExpiryCause;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::MotionPassPlugin;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::Rest;
use mcrs_minecraft_engine_entity_motion::ServerMotionPlugin;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob_attributes::{Attributes, spawn_attributes};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_engine_tick::CommandSettle;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Pushable;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_motion_state::motion_row;
use mcrs_minecraft_physics_fixtures::TestFixture;
use mcrs_minecraft_pose::Pose;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

#[derive(Resource)]
struct Ground(TestFixture);

#[derive(SystemParam)]
struct GroundBlocks<'w> {
    ground: Res<'w, Ground>,
}

impl BlockSource for GroundBlocks<'static> {
    fn lend(source: &SystemParamItem<'_, '_, Self>, pass: impl BlockPass) {
        let fixture = &source.ground.0;
        pass.run(&fixture.world, &fixture.tables);
    }
}

fn advance_clock(mut clock: ResMut<BirthClock>) {
    clock.0 += 1;
}

fn grid_app() -> App {
    ComputeTaskPool::get_or_init(TaskPool::default);
    let mut app = App::new();
    app.add_plugins((MotionPassPlugin, DamagePlugin));
    app
}

fn app(crowding: Crowding) -> App {
    let mut app = grid_app();
    app.insert_resource(Ground(TestFixture::new()));
    app.init_resource::<BirthClock>();
    app.add_plugins(ServerMotionPlugin::<GroundBlocks<'static>>::default());
    app.insert_resource(crowding);
    app.add_systems(FixedFirst, advance_clock);
    app
}

fn start(position: DVec3) -> BodyStart {
    BodyStart {
        no_gravity: true,
        ..BodyStart::new(BodyState {
            position,
            ..BodyState::default()
        })
    }
}

fn mob(app: &mut App, index: u32, position: DVec3) -> Entity {
    spawn_mob(app, index, start(position))
}

fn spawn_mob(app: &mut App, index: u32, start: BodyStart) -> Entity {
    spawn_kind(app, EntityType::Zombie, index, start)
}

fn spawn_kind(app: &mut App, entity_type: EntityType, index: u32, start: BodyStart) -> Entity {
    let key = EntityUuid::from_u128(u128::from(index));
    let id = MotionId(EntityId(index));
    let world = app.world_mut();
    let entity = world.spawn((id, Age::new(0))).id();
    spawn_server_body(world.commands().entity(entity), key, entity_type, start);
    if let Some(bases) = mcrs_minecraft_entity::attribute_bases(entity_type) {
        spawn_attributes(
            world.commands().entity(entity),
            AttributeInstances::new(bases),
        );
    }
    world.flush();
    spawn_health(world.commands().entity(entity), InitialHealth::new(20.0));
    world.flush();
    entity
}

fn request(app: &mut App, target: Entity, write: BodyWrite) {
    app.world_mut()
        .write_message(BodyRequest::new(target, write));
}

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedFirst);
    app.world_mut().run_schedule(FixedUpdate);
}

fn body(app: &App, entity: Entity) -> BodyState {
    *app.world().get::<Body>(entity).expect("a mob").state()
}

#[test]
fn phy_grv_020_a_spider_climbs_the_wall_it_touches_and_stops_when_the_wall_is_gone() {
    let mut app = app(Crowding::default());
    let wall = [BlockPos::new(-2, 64, 2), BlockPos::new(2, 80, 2)];
    let mut ground = app.world_mut().resource_mut::<Ground>();
    let stone = ground.0.blocks.stone;
    ground
        .0
        .world
        .fill(BlockPos::new(-2, 63, -2), BlockPos::new(2, 63, 4), stone);
    ground.0.world.fill(wall[0], wall[1], stone);
    let spider = spawn_kind(
        &mut app,
        EntityType::Spider,
        1,
        BodyStart::at(DVec3::new(0.5, 64.0, 1.2)),
    );
    app.world_mut().entity_mut(spider).insert(Steering {
        input: MoveInput {
            forward: 1.0,
            ..MoveInput::default()
        },
        speed: 0.3,
        ..Steering::default()
    });
    let ticks: Vec<BodyState> = (0..20)
        .map(|_| {
            tick(&mut app);
            body(&app, spider)
        })
        .collect();
    let contact = ticks
        .iter()
        .position(|body| body.flags.horizontal_collision)
        .expect("the spider reaches the wall");
    assert!(contact < 10, "{contact}");
    let rise = (0.2 - 0.08) * f64::from(0.98_f32);
    for pair in ticks[contact + 1..].windows(2) {
        let [before, after] = pair else {
            panic!("a window of two ticks");
        };
        assert!((after.velocity.y - rise).abs() < 1.0e-9, "{after:?}");
        assert!(
            (after.position.y - before.position.y - before.velocity.y).abs() < 1.0e-9,
            "{before:?} {after:?}"
        );
    }
    assert_eq!(app.world().get::<Climbing>(spider), Some(&Climbing(true)));
    app.world_mut()
        .resource_mut::<Ground>()
        .0
        .world
        .fill(wall[0], wall[1], BlockStateId::AIR);
    tick(&mut app);
    assert_eq!(app.world().get::<Climbing>(spider), Some(&Climbing(false)));
}

#[test]
fn phy_ord_012_a_body_on_a_climbable_block_is_not_pushed() {
    let mut app = app(Crowding::default());
    let mut ground = app.world_mut().resource_mut::<Ground>();
    let scaffolding = ground.0.blocks.scaffolding;
    ground.0.world.set(BlockPos::new(0, 64, 0), scaffolding);
    let climber = mob(&mut app, 1, DVec3::new(0.5, 64.0, 0.5));
    let player = EntityUuid::from_u128(100);
    app.world_mut().spawn((
        Player,
        Owner(PlayerSession(1)),
        player,
        Transform::from_translation(DVec3::new(0.5, 64.0, 0.5)),
        PlayerGameMode(GameMode::Survival),
        Pose::Standing,
    ));
    tick(&mut app);
    let other = mob(&mut app, 2, DVec3::new(1.1, 64.0, 0.5));
    tick(&mut app);
    assert_eq!(body(&app, climber).velocity.x, 0.0);
    assert!(body(&app, other).velocity.x > 0.0);
    let grid = app.world().resource::<BodyGrid>();
    let flags = grid
        .tile(TileKey::new(0, 0, 0))
        .rows()
        .iter()
        .find(|row| row.key == player)
        .expect("the player is in the grid")
        .flags;
    assert!(!flags.contains(GridFlags::PUSHABLE), "{flags:?}");
}

#[test]
fn two_overlapping_mobs_push_each_other_apart() {
    let mut app = app(Crowding::default());
    let left = mob(&mut app, 1, DVec3::new(0.5, 64.0, 0.5));
    let right = mob(&mut app, 2, DVec3::new(0.7, 64.0, 0.5));
    let far = mob(&mut app, 3, DVec3::new(20.5, 64.0, 0.5));
    tick(&mut app);
    let [left, right, far] = [left, right, far].map(|entity| body(&app, entity));
    assert!(left.velocity.x < 0.0, "{left:?}");
    assert_eq!(right.velocity.x, -left.velocity.x);
    assert_eq!(far.velocity, DVec3::ZERO);
}

#[test]
fn the_body_grid_equals_a_full_rebuild_after_spawn_move_death_and_despawn() {
    let mut app = grid_app();
    let mobs: Vec<Entity> = [0.5, 3.0, 31.5, 40.0, -10.0]
        .into_iter()
        .zip(1..)
        .map(|(x, index)| mob(&mut app, index, DVec3::new(x, 64.0, 0.5)))
        .collect();
    tick(&mut app);
    assert_grid_rebuilt(&mut app);
    let [first, second, third, fourth, fifth] = mobs[..] else {
        panic!("five mobs");
    };
    request(
        &mut app,
        first,
        BodyWrite::Position(DVec3::new(70.0, 64.0, 0.5)),
    );
    kill(&mut app, second);
    app.world_mut().despawn(third);
    app.world_mut().entity_mut(fourth).remove::<MotionId>();
    app.world_mut().entity_mut(fifth).remove::<EntityType>();
    mob(&mut app, 6, DVec3::new(-10.2, 64.0, 0.5));
    tick(&mut app);
    assert_grid_rebuilt(&mut app);
}

#[test]
fn the_body_grid_equals_a_full_rebuild_while_mobs_push_each_other() {
    let mut app = app(Crowding::default());
    for (index, x) in (1..).zip([0.5, 0.7, 0.9]) {
        mob(&mut app, index, DVec3::new(x, 64.0, 0.5));
    }
    tick(&mut app);
    for _ in 0..5 {
        let before = rebuilt_tiles(&mut app);
        tick(&mut app);
        assert_eq!(grid_tiles(&app), before);
    }
}

const TILES: [TileKey; 6] = [
    TileKey::new(-2, 0, 0),
    TileKey::new(-1, 0, 0),
    TileKey::new(0, 0, 0),
    TileKey::new(1, 0, 0),
    TileKey::new(2, 0, 0),
    TileKey::new(3, 0, 0),
];

fn assert_grid_rebuilt(app: &mut App) {
    let expected = rebuilt_tiles(app);
    assert_eq!(grid_tiles(app), expected);
}

fn rebuilt_tiles(app: &mut App) -> Vec<Vec<GridRow>> {
    let world = app.world_mut();
    let rows: Vec<GridRow> = (world.query_filtered::<(
        &EntityUuid,
        &Body,
        &StepOutcome,
        &MotionId,
        &Attributes,
        Has<Dying>,
    ), (With<Gait>, With<EntityType>)>())
    .iter(world)
    .map(|(key, body, outcome, id, attributes, dying)| {
        let liveness = if dying {
            Liveness::Dying
        } else {
            Liveness::Alive
        };
        let scale = attributes.instances().value_or_default(Attribute::Scale);
        grid_row(
            *key,
            body.state(),
            outcome.path,
            &motion_row(EntityType::Zombie).expect("a zombie has a motion row"),
            scale,
            id.0,
            pushable_flags(Pushable::Living, liveness, &GaitState::default()),
        )
    })
    .collect();
    let rebuild = |tile: TileKey| {
        let inside: Vec<GridRow> = (rows.iter())
            .filter(|row| TileKey::at(row.position) == tile)
            .copied()
            .collect();
        let mut bodies = TileBodies::default();
        bodies.fill(tile, &inside);
        bodies.rows().to_vec()
    };
    TILES.map(rebuild).to_vec()
}

fn grid_tiles(app: &App) -> Vec<Vec<GridRow>> {
    let grid = app.world().resource::<BodyGrid>();
    TILES.map(|tile| grid.tile(tile).rows().to_vec()).to_vec()
}

#[test]
fn the_pass_turns_a_mob_to_the_wanted_rotation_of_each_step() {
    let mut app = app(Crowding::default());
    let zombie = mob(&mut app, 1, DVec3::new(0.5, 64.0, 0.5));
    let yaw = |app: &App| {
        let world = app.world();
        let living = world.get::<Gait>(zombie).is_some();
        let orientation = world.get::<Orientation>(zombie)?;
        living.then_some(orientation.state().yaw)
    };
    for wanted in [90.0, 10.0] {
        let mut steering = Steering::default();
        steering.wanted.yaw = wanted;
        app.world_mut().entity_mut(zombie).insert(steering);
        tick(&mut app);
        assert_eq!(yaw(&app), Some(wanted));
    }
}

#[test]
fn a_held_mob_keeps_its_orientation_against_the_wanted_rotation() {
    let mut app = app(Crowding::default());
    let zombie = mob(&mut app, 1, DVec3::new(0.5, 64.0, 0.5));
    let before = *app
        .world()
        .get::<Orientation>(zombie)
        .expect("a mob")
        .state();
    let mut steering = Steering::default();
    steering.wanted.yaw = before.yaw + 90.0;
    steering.wanted.head_yaw = before.head_yaw + 45.0;
    app.world_mut()
        .entity_mut(zombie)
        .insert((steering, MotionHold));
    tick(&mut app);
    let after = *app
        .world()
        .get::<Orientation>(zombie)
        .expect("a mob")
        .state();
    assert_eq!(after, before);
}

fn kill(app: &mut App, entity: Entity) {
    let key = *app.world().get::<EntityUuid>(entity).expect("a mob");
    let target = HitTarget {
        entity,
        key,
        position: body(app, entity).position,
    };
    app.world_mut().resource_mut::<PendingHits>().push(
        target,
        WriterKey::Command { sequence: 0 },
        Hit::new(f32::MAX, DamageSource::of(0)),
        None,
    );
}

#[test]
fn dying_mobs_do_not_step_at_the_twentieth_tick_and_expire_in_key_order() {
    let mut app = app(Crowding::default());
    let mobs: Vec<Entity> = (1..=3)
        .rev()
        .map(|index| {
            mob(
                &mut app,
                index,
                DVec3::new(f64::from(index) * 4.0, 64.0, 0.5),
            )
        })
        .collect();
    for &mob in &mobs {
        kill(&mut app, mob);
    }
    tick(&mut app);
    let dying = app.world().get::<Dying>(mobs[0]);
    assert_eq!(
        dying.map(|dying| dying.state().death_time),
        Some(1),
        "the hit kills the mob before its step, which counts the death"
    );
    for _ in 2..20 {
        tick(&mut app);
        assert_eq!(app.world().resource::<Expired>().entries(), []);
    }
    let bodies = |app: &App| mobs.iter().map(|&mob| body(app, mob)).collect::<Vec<_>>();
    let before = bodies(&app);
    assert!(
        before.iter().all(|body| body.position.y < 64.0),
        "a dying body falls: {before:?}"
    );
    tick(&mut app);
    assert_eq!(bodies(&app), before, "no step at a death time of 20");
    let expected: Vec<Expiry> = (1..=3)
        .map(|index| Expiry {
            entity: mobs[3 - index],
            key: EntityUuid::from_u128(index as u128),
            cause: ExpiryCause::Death,
        })
        .collect();
    assert_eq!(app.world().resource::<Expired>().entries(), expected);
}

#[test]
fn a_dying_body_falls_as_a_walker_without_input() {
    let walker = [-0.0784000015258789, -0.1552320045166016];
    let steering = Steering {
        input: MoveInput {
            sideways: 1.0,
            vertical: 1.0,
            forward: 1.0,
        },
        jump: true,
        speed: 0.3,
        ..Steering::default()
    };
    let cases = [
        ("no gravity flag", TravelState::Open, None, walker),
        ("travel closed", TravelState::Closed, None, walker),
        ("with input", TravelState::Open, Some(steering), walker),
    ];
    for (name, travel, steering, expected) in cases {
        let mut app = app(Crowding::default());
        let mut start = start(DVec3::new(0.5, 64.0, 0.5));
        start.travel = travel;
        let entity = spawn_mob(&mut app, 1, start);
        let mut spawned = app.world_mut().entity_mut(entity);
        if let Some(steering) = steering {
            spawned.insert(steering);
        }
        kill(&mut app, entity);
        let velocities: Vec<DVec3> = (0..2)
            .map(|_| {
                tick(&mut app);
                body(&app, entity).velocity
            })
            .collect();
        let expected: Vec<DVec3> = expected.map(|y| DVec3::new(0.0, y, 0.0)).into();
        assert_eq!(velocities, expected, "{name}");
    }
}

#[test]
fn crowd_candidates_come_out_in_uuid_order_and_list_only_lower_keys_alive_at_the_start() {
    let crowding = Crowding {
        rules: PushRules {
            max_entity_cramming: 3,
            ..PushRules::default()
        },
        damage_type: Some(0),
    };
    let mut app = app(crowding);
    let mobs: Vec<Entity> = (1..=8)
        .rev()
        .map(|index| mob(&mut app, index, DVec3::new(0.5, 64.0, 0.5)))
        .collect();
    let mut most = 0;
    let mut listed_before = 0;
    let mut listed_after = 0;
    for step in 0..20 {
        if step == 10
            && let Some(&lowest) = mobs.last()
        {
            kill(&mut app, lowest);
            tick(&mut app);
        }
        tick(&mut app);
        let crowds = app.world().resource::<CrowdCandidates>();
        let keys: Vec<EntityUuid> = crowds
            .entries()
            .iter()
            .map(|candidate| candidate.key)
            .collect();
        assert!(keys.is_sorted(), "{keys:?}");
        most = most.max(keys.len());
        for candidate in crowds.entries() {
            for member in crowds.members(candidate) {
                assert!(member.key < candidate.key, "{member:?} of {candidate:?}");
                let lowest = member.key == EntityUuid::from_u128(1);
                if step < 10 {
                    listed_before += usize::from(lowest);
                } else {
                    assert!(
                        !lowest,
                        "a body that is dying at the start of the tick is no candidate"
                    );
                    listed_after += 1;
                }
            }
        }
    }
    assert!(most >= 2, "a crowded tick has two candidates or more");
    assert!(
        listed_before > 0 && listed_after > 0,
        "the lowest key is listed while it lives, and a crowd lists members after its death: {listed_before} {listed_after}"
    );
}

#[test]
fn the_mover_collection_stays_off_once_its_queue_is_empty() {
    let mut app = app(Crowding::default());
    let mobs =
        [(1, 0.5), (2, 0.7)].map(|(index, x)| mob(&mut app, index, DVec3::new(x, 64.0, 0.5)));
    tick(&mut app);
    tick(&mut app);
    assert!(!app.world().resource::<Movers>().entities().is_empty());
    for entity in mobs {
        app.world_mut().despawn(entity);
    }
    tick(&mut app);
    tick(&mut app);
    let changed = |app: &App| app.world().resource_ref::<Movers>().last_changed();
    let before = changed(&app);
    tick(&mut app);
    assert_eq!(changed(&app), before);
}

#[test]
fn a_body_moved_by_a_command_is_a_mover_at_the_end_of_its_tick() {
    let mut app = grid_app();
    let pushed = mob(&mut app, 1, DVec3::new(0.5, 64.0, 0.5));
    let world = app.world_mut();
    world.run_schedule(FixedFirst);
    request(&mut app, pushed, BodyWrite::Impulse(DVec3::X));
    let world = app.world_mut();
    world.run_schedule(CommandSettle);
    world.run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Movers>().entities(), [pushed]);
}

#[test]
fn a_body_at_rest_for_a_step_shows_no_change() {
    const TICKS_UNTIL_A_MOB_RESTS: u32 = 21;
    let mut app = app(Crowding::default());
    let still = DVec3::new(0.5, 64.0, 0.5);
    let zombie = mob(&mut app, 1, still);
    let resting = still + DVec3::X * 8.0;
    let item = app.world_mut().spawn_empty().id();
    spawn_server_body(
        app.world_mut().commands().entity(item),
        EntityUuid::from_u128(2),
        EntityType::Item,
        BodyStart {
            no_gravity: true,
            ..BodyStart::new(BodyState {
                position: resting,
                ..BodyState::default()
            })
        },
    );
    app.world_mut().flush();
    for _ in 0..TICKS_UNTIL_A_MOB_RESTS {
        tick(&mut app);
    }
    let changes = |app: &App, entity: Entity| {
        let world = app.world();
        let entity = world.entity(entity);
        let age = entity.get::<Age>().map(|age| age.get());
        let changed = [
            entity.get_ref::<Body>().map(|part| part.last_changed()),
            entity.get_ref::<Rest>().map(|part| part.last_changed()),
            entity
                .get_ref::<Orientation>()
                .map(|part| part.last_changed()),
            entity.get_ref::<Gait>().map(|part| part.last_changed()),
        ];
        (age, changed)
    };
    for (name, entity, position) in [("mob", zombie, still), ("item", item, resting)] {
        let (age, before) = changes(&app, entity);
        tick(&mut app);
        let (stepped, after) = changes(&app, entity);
        assert_eq!(stepped, age.map(|age| age + 1), "{name} steps");
        assert_eq!(after, before, "{name}");
        assert_eq!(body(&app, entity).position, position, "{name} rests");
    }
}

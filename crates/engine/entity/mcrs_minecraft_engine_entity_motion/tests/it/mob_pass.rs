use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::ResMut;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::PushRules;
use mcrs_minecraft_body_grid::TileBodies;
use mcrs_minecraft_body_grid::grid_row;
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
use mcrs_minecraft_engine_entity_motion::CrowdCandidates;
use mcrs_minecraft_engine_entity_motion::Crowding;
use mcrs_minecraft_engine_entity_motion::Expired;
use mcrs_minecraft_engine_entity_motion::Expiry;
use mcrs_minecraft_engine_entity_motion::ExpiryCause;
use mcrs_minecraft_engine_entity_motion::MotionPassPlugin;
use mcrs_minecraft_engine_entity_motion::MotionStep;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::RequestAttempt;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_tick::CommandSettle;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::RequestOrder;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_entity_tick::EntityState;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::Category;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_physics_fixtures::TestFixture;

#[derive(Resource)]
struct Ground {
    fixture: TestFixture,
    crowding: Crowding,
    tick: u64,
}

fn drive(mut ground: ResMut<Ground>, mut step: MotionStep) {
    ground.tick += 1;
    let Ground {
        fixture,
        crowding,
        tick,
    } = &*ground;
    step.run(
        &fixture.world,
        &fixture.tables,
        Side::Server { authority: true },
        *tick,
        crowding,
    );
}

fn grid_app() -> App {
    ComputeTaskPool::get_or_init(TaskPool::default);
    let mut app = App::new();
    app.add_plugins((MotionPassPlugin, DamagePlugin));
    app
}

fn app(crowding: Crowding) -> App {
    let mut app = grid_app();
    app.insert_resource(Ground {
        fixture: TestFixture::new(),
        crowding,
        tick: 0,
    });
    app.add_systems(FixedUpdate, drive.in_set(MotionSteps));
    app
}

fn mob(app: &mut App, index: u32, position: DVec3) -> Entity {
    let motion = MotionRow::zombie();
    let mut state = EntityState::living(
        EntityUuid::from_u128(u128::from(index)),
        BodyState {
            position,
            ..BodyState::default()
        },
    );
    state.no_gravity = true;
    let id = MotionId(EntityId(u64::from(index)));
    let world = app.world_mut();
    let entity = world
        .spawn((MotionState(state), state.key, MotionKind(motion), id))
        .id();
    spawn_health(world.commands().entity(entity), InitialHealth::new(20.0));
    world.flush();
    entity
}

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedFirst);
    app.world_mut().run_schedule(FixedUpdate);
}

fn state(app: &App, entity: Entity) -> EntityState {
    app.world().get::<MotionState>(entity).expect("a mob").0
}

fn edit(app: &mut App, entity: Entity, change: impl FnOnce(&mut EntityState)) {
    let mut state = (app.world_mut().get_mut::<MotionState>(entity)).expect("a mob");
    change(&mut state.0);
}

#[test]
fn two_overlapping_mobs_push_each_other_apart() {
    let mut app = app(Crowding::default());
    let left = mob(&mut app, 1, DVec3::new(0.5, 64.0, 0.5));
    let right = mob(&mut app, 2, DVec3::new(0.7, 64.0, 0.5));
    let far = mob(&mut app, 3, DVec3::new(20.5, 64.0, 0.5));
    tick(&mut app);
    let [left, right, far] = [left, right, far].map(|entity| state(&app, entity).body);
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
    edit(&mut app, first, |state| state.body.position.x = 70.0);
    kill(&mut app, second);
    app.world_mut().despawn(third);
    app.world_mut().entity_mut(fourth).remove::<MotionId>();
    app.world_mut().entity_mut(fifth).remove::<MotionKind>();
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
    let rows: Vec<GridRow> = (world.query::<(
        &MotionState,
        &MotionKind,
        &MotionId,
        Option<&Attributes>,
        Has<Dying>,
    )>())
    .iter(world)
    .filter_map(|(state, kind, id, attributes, dying)| {
        let flags = if dying {
            GridFlags::empty()
        } else {
            GridFlags::PUSHABLE
        };
        let scale = attributes
            .and_then(|attributes| attributes.instances().value(Attribute::Scale))
            .unwrap_or(Attribute::Scale.definition().default);
        grid_row(&state.0, &kind.0, scale, id.0, flags)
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
        let state = state(app, zombie);
        state.is_living().then_some(state.orientation.yaw)
    };
    for wanted in [90.0, 10.0] {
        let mut steering = Steering::default();
        steering.wanted.yaw = wanted;
        app.world_mut().entity_mut(zombie).insert(steering);
        tick(&mut app);
        assert_eq!(yaw(&app), Some(wanted));
    }
}

fn kill(app: &mut App, entity: Entity) {
    let state = state(app, entity);
    let target = HitTarget {
        entity,
        key: state.key,
        position: state.body.position,
    };
    app.world_mut().resource_mut::<PendingHits>().push(
        target,
        WriterKey::Command { sequence: 0 },
        0,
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
    let bodies = |app: &App| {
        mobs.iter()
            .map(|&mob| state(app, mob).body)
            .collect::<Vec<_>>()
    };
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
    let bee = MotionRow {
        category: Category::Omnidirectional,
        ..MotionRow::zombie()
    };
    let walker = [-0.0784000015258789, -0.1552320045166016];
    let omnidirectional = [-0.0728000020980835, -0.13904800591659552];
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
        (
            "no gravity flag",
            MotionRow::zombie(),
            TravelState::Open,
            None,
            walker,
        ),
        (
            "travel closed",
            MotionRow::zombie(),
            TravelState::Closed,
            None,
            walker,
        ),
        (
            "with input",
            MotionRow::zombie(),
            TravelState::Open,
            Some(steering),
            walker,
        ),
        (
            "omnidirectional",
            bee,
            TravelState::Open,
            Some(steering),
            omnidirectional,
        ),
    ];
    for (name, row, travel, steering, expected) in cases {
        let mut app = app(Crowding::default());
        let entity = mob(&mut app, 1, DVec3::new(0.5, 64.0, 0.5));
        let mut spawned = app.world_mut().entity_mut(entity);
        spawned.insert(MotionKind(row));
        if let Some(steering) = steering {
            spawned.insert(steering);
        }
        edit(&mut app, entity, |state| {
            state.travel = travel;
        });
        kill(&mut app, entity);
        let velocities: Vec<DVec3> = (0..2)
            .map(|_| {
                tick(&mut app);
                state(&app, entity).body.velocity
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
    world.write_message(BodyRequest {
        target: pushed,
        order: RequestOrder::Arrival,
        write: BodyWrite::Impulse(DVec3::X),
        attempt: RequestAttempt::First,
    });
    world.run_schedule(CommandSettle);
    world.run_schedule(FixedUpdate);
    assert_eq!(app.world().resource::<Movers>().entities(), [pushed]);
}

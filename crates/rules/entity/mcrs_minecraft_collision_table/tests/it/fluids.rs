use glam::DVec3;
use mcrs_minecraft_collision_query::NoEntities;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::LivingMoving;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::Moving;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::TickOutcome;
use mcrs_minecraft_entity_tick::tick_entity;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_row::Category;
use mcrs_minecraft_motion_row::MotionRow;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::FluidContact;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::LavaCurrent;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_physics_fixtures::TestWorld;
use mcrs_minecraft_pose::Dimensions;
use mcrs_voxel::BlockPos;

use crate::common;
use crate::fixture::state_of;

const TOLERANCE: f64 = 1.0e-7;
const MIDDLE: DVec3 = DVec3::new(0.5, 0.0, 0.5);

type Fill<'a> = ([i32; 3], [i32; 3], &'a str);

fn world(fills: &[Fill<'_>]) -> TestWorld {
    let mut world = TestWorld::new();
    for &(min, max, block) in fills {
        world.fill(BlockPos::from(min), BlockPos::from(max), state_of(block));
    }
    world
}

fn body(position: DVec3, velocity: DVec3) -> BodyState {
    BodyState {
        position,
        velocity,
        ..BodyState::default()
    }
}

fn tick(
    world: &TestWorld,
    kind: EntityType,
    body: BodyState,
    steering: Steering,
) -> (BodyState, Vec<BlockAction>) {
    tick_in(world, kind, body, steering, LavaCurrent::Normal)
}

fn tick_in(
    world: &TestWorld,
    kind: EntityType,
    mut body: BodyState,
    steering: Steering,
    lava_current: LavaCurrent,
) -> (BodyState, Vec<BlockAction>) {
    let tables = Tables::new(common::table().clone());
    let mut world = world.clone();
    world.build_masks(&tables.collision);
    let size = EntitySize::of(kind);
    let dimensions = Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height);
    let row = MotionRow::living(Category::Walker, dimensions);
    let orientation = OrientationState::default();
    let mut actions = Vec::new();
    let moving = Moving {
        key: EntityUuid::from_u128(0),
        kind: &row,
        body: &mut body,
        age: 1,
        phase: 0,
        last_path: &mut MovePath::default(),
        rest: &mut RestState::default(),
        no_gravity: false,
        lava_current,
        game_time: 0,
        living: Some(LivingMoving {
            steering: Some(&steering),
            gait: &mut GaitState::default(),
            orientation: &orientation,
            attributes: MotionAttributes::default(),
            effects: MotionEffects::default(),
            travel: TravelState::default(),
            walks_on_powder_snow: false,
            liveness: Liveness::Alive,
        }),
    };
    tick_entity(
        View::new(&world, &NoEntities, &tables),
        Side::Server { authority: true },
        moving,
        true,
        &mut actions,
        &mut Scratch::new(),
    );
    (body, actions)
}

fn assert_near(actual: DVec3, expected: DVec3, case: &str) {
    assert!(
        (actual - expected).abs().max_element() <= TOLERANCE,
        "{case}: {actual} against {expected}"
    );
}

#[test]
fn fld_phy_002_and_003_a_mob_slows_and_sinks_in_a_fluid() {
    let cases = [
        (EntityType::Pig, "water", 8.0, [0.08, -0.005]),
        (EntityType::Pig, "lava", 8.0, [0.05, -0.02]),
        (EntityType::Pig, "lava[level=6]", 2.0, [0.05, -0.025]),
    ];
    for (kind, fluid, amount, [x, y]) in cases {
        let world = world(&[([-4, 0, -4], [4, 0, 4], fluid)]);
        let start = body(MIDDLE, DVec3::new(0.1, 0.0, 0.0));
        let (end, _) = tick(&world, kind, start, Steering::default());
        let case = format!("{kind:?} in {fluid}");
        assert_near(end.velocity, DVec3::new(x, y, 0.0), &case);
        let height = f64::from(amount / 9.0_f32);
        let expected = if fluid == "water" {
            FluidContact {
                water_height: height,
                path_water: true,
                ..FluidContact::default()
            }
        } else {
            FluidContact {
                lava_height: height,
                ..FluidContact::default()
            }
        };
        assert_eq!(end.fluid, expected, "{case}");
    }
}

#[test]
fn fld_det_003_and_phy_001_a_path_through_water_removes_the_fall() {
    let cases = [("water", true), ("lava", false)];
    for (fluid, is_water) in cases {
        let world = world(&[
            ([-2, -1, -2], [2, -1, 2], "stone"),
            ([-2, 0, -2], [2, 0, 2], fluid),
        ]);
        let start = BodyState {
            fall_distance: 10.0,
            ..body(MIDDLE + DVec3::Y * 1.5, DVec3::new(0.0, -3.0, 0.0))
        };
        let (end, actions) = tick(&world, EntityType::Pig, start, Steering::default());
        let expected = FluidContact {
            path_water: is_water,
            ..FluidContact::default()
        };
        assert_eq!(end.fluid, expected, "{fluid}");
        let falls = actions
            .iter()
            .any(|action| matches!(action, BlockAction::Fall { .. }));
        assert_eq!(falls, !is_water, "{fluid}: {actions:?}");
    }
    let lava = world(&[([-2, 0, -2], [2, 0, 2], "lava")]);
    let start = BodyState {
        fall_distance: 4.0,
        ..body(MIDDLE, DVec3::ZERO)
    };
    let (end, _) = tick(&lava, EntityType::Pig, start, Steering::default());
    assert_eq!(end.fall_distance, 2.0);
}

#[test]
fn fld_cur_002_the_current_pushes_the_types_that_it_can_push() {
    let slope = |source, near, far| {
        [
            ([-1, 0, -1], [1, 0, 1], near),
            ([-1, 0, 0], [-1, 0, 0], source),
            ([1, 0, 0], [1, 0, 0], far),
            ([-1, -1, -1], [1, -1, 1], "stone"),
        ]
    };
    let water = slope("water", "water[level=1]", "water[level=2]");
    let lava = slope("lava", "lava[level=1]", "lava[level=2]");
    let shaft = |wall| {
        [
            ([-1, 0, -1], [1, 0, 1], wall),
            ([0, 0, 0], [0, 0, 0], "water[level=8]"),
        ]
    };
    let cases = [
        (
            "pig on a slope",
            EntityType::Pig,
            world(&water),
            LavaCurrent::Normal,
            [0.0112, 0.0],
        ),
        (
            "pig in slow lava",
            EntityType::Pig,
            world(&lava),
            LavaCurrent::Normal,
            [0.00225, 0.0],
        ),
        (
            "pig in fast lava",
            EntityType::Pig,
            world(&lava),
            LavaCurrent::Fast,
            [0.0035, 0.0],
        ),
        (
            "pig beside a wall",
            EntityType::Pig,
            world(&shaft("stone")),
            LavaCurrent::Normal,
            [0.0, -0.0162],
        ),
        (
            "pig beside ice",
            EntityType::Pig,
            world(&shaft("ice")),
            LavaCurrent::Normal,
            [0.0, -0.005],
        ),
    ];
    for (case, kind, world, lava_current, [x, y]) in cases {
        let start = body(MIDDLE, DVec3::ZERO);
        let (end, _) = tick_in(&world, kind, start, Steering::default(), lava_current);
        assert_near(
            end.velocity * DVec3::new(1.0, f64::from(u8::from(y != 0.0)), 1.0),
            DVec3::new(x, y, 0.0),
            case,
        );
    }
}

#[test]
fn fld_bbl_001_a_bubble_column_moves_a_mob_up_or_down() {
    let cases = [
        ("bubble_column[drag=false]", "water", 0.055),
        ("bubble_column[drag=false]", "air", 0.095),
        ("bubble_column[drag=true]", "water", -0.035),
        ("bubble_column[drag=true]", "air", -0.035),
    ];
    for (column, above, y) in cases {
        let world = world(&[
            ([-2, 0, -2], [2, 0, 2], "water"),
            ([0, 0, 0], [0, 0, 0], column),
            ([-2, 1, -2], [2, 1, 2], above),
        ]);
        let (end, _) = tick(
            &world,
            EntityType::Pig,
            body(MIDDLE, DVec3::ZERO),
            Steering::default(),
        );
        assert_near(
            end.velocity,
            DVec3::new(0.0, y, 0.0),
            &format!("{column} below {above}"),
        );
    }
}

#[test]
fn fld_phy_005_and_006_and_grv_019_a_jump_climbs_only_when_the_place_above_allows_it() {
    let bank: &[Fill<'_>] = &[
        ([-2, 0, -2], [0, 0, 2], "water"),
        ([1, 0, -2], [1, 0, 2], "stone"),
    ];
    let ladder: &[Fill<'_>] = &[([0, 0, 0], [0, 0, 0], "ladder[facing=north]")];
    let jump = Steering {
        jump: true,
        ..Steering::default()
    };
    let cases = [
        (bank, 0.5, [0.2, 0.0], 0.3),
        (bank, 0.0, [0.2, 0.0], 0.027),
        (ladder, 0.9, [0.0, 0.1176], 0.036848),
    ];
    for (fills, height, [x, velocity_y], y) in cases {
        let world = world(fills);
        let start = body(MIDDLE + DVec3::Y * height, DVec3::new(x, velocity_y, 0.0));
        let (end, _) = tick(&world, EntityType::Pig, start, jump);
        assert_near(
            end.velocity,
            DVec3::new(0.0, y, 0.0),
            &format!("a pig {height} above the bottom of {fills:?}"),
        );
    }
}

#[test]
fn fld_det_002_a_chunk_that_is_not_loaded_removes_the_contact() {
    let mut world = world(&[([12, 0, 4], [15, 0, 12], "water")]);
    let start = body(DVec3::new(15.5, 0.0, 8.5), DVec3::ZERO);
    let height = |world: &TestWorld| {
        let (end, _) = tick(world, EntityType::Pig, start, Steering::default());
        end.fluid.water_height
    };
    assert_eq!(height(&world), f64::from(8.0_f32 / 9.0));
    world.unload_chunk(1, 0);
    assert_eq!(height(&world), 0.0);
}

#[test]
fn ien_mov_001_005_007_a_fluid_floats_slows_and_carries_an_item() {
    let still = |fluid| world(&[([-4, 0, -4], [4, 0, 4], fluid)]);
    let slope = |source, near, far| {
        world(&[
            ([-1, 0, -1], [1, 0, 1], near),
            ([-1, 0, 0], [-1, 0, 0], source),
            ([1, 0, 0], [1, 0, 0], far),
            ([-1, -1, -1], [1, -1, 1], "stone"),
        ])
    };
    let water = slope("water", "water[level=1]", "water[level=2]");
    let lava = slope("lava", "lava[level=1]", "lava[level=2]");
    let normal = LavaCurrent::Normal;
    let cases = [
        (
            "dry",
            still("air"),
            normal,
            0.0,
            [0.1, 0.0],
            [0.098, -0.0392],
            false,
        ),
        (
            "dry, stopped by a floor",
            world(&[([-4, -1, -4], [4, -1, 4], "stone")]),
            normal,
            0.0,
            [0.0, -0.5],
            [0.0, 0.0],
            true,
        ),
        (
            "deep water",
            still("water"),
            normal,
            0.0,
            [0.1, 0.0],
            [0.09702, 0.00049],
            true,
        ),
        (
            "shallow water",
            still("water[level=7]"),
            normal,
            0.05,
            [0.1, 0.0],
            [0.098, -0.0392],
            true,
        ),
        (
            "lava",
            still("lava"),
            normal,
            0.0,
            [0.1, 0.0],
            [0.0931, 0.00049],
            true,
        ),
        (
            "flowing water",
            water,
            normal,
            0.0,
            [0.0, 0.0],
            [0.027_582_8, 0.00049],
            true,
        ),
        (
            "flowing lava",
            lava.clone(),
            normal,
            0.0,
            [0.0, 0.0],
            [0.006_522_833, 0.00049],
            true,
        ),
        (
            "fast lava",
            lava,
            LavaCurrent::Fast,
            0.0,
            [0.0, 0.0],
            [0.013_517, 0.00049],
            true,
        ),
    ];
    for (case, world, lava_current, height, [vx, vy], [x, y], needs_sync) in cases {
        let start = body(MIDDLE + DVec3::Y * height, DVec3::new(vx, vy, 0.0));
        let (end, outcome) = tick_item(&world, start, lava_current);
        assert_near(end.velocity, DVec3::new(x, y, 0.0), case);
        assert_eq!(outcome.needs_sync, needs_sync, "{case}");
    }
}

#[test]
fn xp_orb_001_002_003_an_orb_swims_with_its_eyes_in_water_and_hops_in_lava() {
    let pool = |block| world(&[([-2, 0, -2], [2, 0, 2], block)]);
    let covered = world(&[
        ([-2, 0, -2], [2, 0, 2], "water"),
        ([-2, 1, -2], [2, 1, 2], "stone"),
    ]);
    let source = EntityUuid::from_u128(0x0123_4567_89ab_cdef);
    let cases = [
        (
            "dry",
            world(&[]),
            0,
            0.0,
            [0.1, 0.0],
            [0.098, -0.0294, 0.0],
            false,
        ),
        (
            "deep water",
            pool("water"),
            0,
            0.0,
            [0.1, 0.0],
            [0.09702, 0.00049, 0.0],
            false,
        ),
        (
            "deep water, top speed",
            pool("water"),
            0,
            0.0,
            [0.0, 0.1],
            [0.0, 0.0588, 0.0],
            false,
        ),
        (
            "eyes above the water",
            pool("water"),
            0,
            0.49,
            [0.0, 0.0],
            [0.0, -0.0294, 0.0],
            false,
        ),
        (
            "eyes above the level, below a ceiling",
            covered,
            0,
            0.49,
            [0.0, 0.0],
            [0.0, 0.00049, 0.0],
            false,
        ),
        (
            "lava",
            pool("lava"),
            7,
            0.0,
            [0.0, 0.0],
            [0.050_778_197, 0.196_000_007, 0.007_041_528],
            true,
        ),
        (
            "lava, one tick later",
            pool("lava"),
            8,
            0.0,
            [0.0, 0.0],
            [0.118_517_551, 0.196_000_007, 0.037_960_708],
            true,
        ),
    ];
    let size = EntitySize::of(EntityType::ExperienceOrb);
    let row = MotionRow::experience_orb(
        Dimensions::scalable(size.width, size.height).with_eye_height(size.eye_height),
    );
    for (case, world, game_time, height, [vx, vy], expected, needs_sync) in cases {
        let subject = Other {
            row,
            key: source,
            game_time,
            lava_current: LavaCurrent::Normal,
        };
        let start = body(MIDDLE + DVec3::Y * height, DVec3::new(vx, vy, 0.0));
        let (end, outcome) = tick_other(&world, subject, start);
        assert_near(end.velocity, DVec3::from_array(expected), case);
        assert_eq!(outcome.needs_sync, needs_sync, "{case}");
    }
}

struct Other {
    row: MotionRow,
    key: EntityUuid,
    game_time: i64,
    lava_current: LavaCurrent,
}

fn tick_item(
    world: &TestWorld,
    body: BodyState,
    lava_current: LavaCurrent,
) -> (BodyState, TickOutcome) {
    let size = EntitySize::of(EntityType::Item);
    let subject = Other {
        row: MotionRow::item(Dimensions::scalable(size.width, size.height)),
        key: EntityUuid::from_u128(0),
        game_time: 0,
        lava_current,
    };
    tick_other(world, subject, body)
}

fn tick_other(world: &TestWorld, subject: Other, mut body: BodyState) -> (BodyState, TickOutcome) {
    let tables = Tables::new(common::table().clone());
    let mut world = world.clone();
    world.build_masks(&tables.collision);
    let moving = Moving {
        key: subject.key,
        kind: &subject.row,
        body: &mut body,
        age: 1,
        phase: 0,
        last_path: &mut MovePath::default(),
        rest: &mut RestState::default(),
        no_gravity: false,
        lava_current: subject.lava_current,
        game_time: subject.game_time,
        living: None,
    };
    let outcome = tick_entity(
        View::new(&world, &NoEntities, &tables),
        Side::Server { authority: true },
        moving,
        true,
        &mut Vec::new(),
        &mut Scratch::new(),
    );
    (body, outcome)
}

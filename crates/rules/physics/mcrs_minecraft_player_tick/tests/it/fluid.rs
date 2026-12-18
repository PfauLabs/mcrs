use glam::DVec3;
use mcrs_minecraft_collision_query::NoBodies;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::Orientation;
use mcrs_minecraft_physics_fixtures::TestFixture;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_tick::Keys;
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;
use mcrs_minecraft_pose::Pose;
use mcrs_voxel::BlockPos;

fn tick_with(fixture: &mut TestFixture, state: &PlayerState, input: &PlayerInput) -> PlayerState {
    let mut out = PlayerState::default();
    fixture.actions.clear();
    tick_player(
        View::new(&fixture.world, &NoBodies, &fixture.tables),
        Side::OwnClient,
        state,
        input,
        &mut out,
        &mut fixture.actions,
        &mut fixture.scratch,
    );
    out
}

fn tick(
    fixture: &mut TestFixture,
    state: &PlayerState,
    keys: Keys,
    yaw: f32,
    pitch: f32,
) -> PlayerState {
    let input = PlayerInput {
        keys,
        rotation: Orientation::facing(yaw, pitch),
        ..PlayerInput::default()
    };
    tick_with(fixture, state, &input)
}

#[test]
fn water_surface_height_exact_boundary_and_waterlogged() {
    let h = f64::from(8.0_f32 / 9.0);

    let mut fixture = TestFixture::new();
    fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        fixture.blocks.stone,
    );
    fixture
        .world
        .set(BlockPos::new(0, 1, 0), fixture.blocks.water);

    let mut at_boundary = PlayerState::new(DVec3::new(0.5, 1.0 + h, 0.5));
    at_boundary.attributes.gravity = 0.0;
    let out_boundary = tick(&mut fixture, &at_boundary, Keys::default(), 0.0, 0.0);
    assert!(
        !out_boundary.body.in_water,
        "exact boundary y == cell_bottom + H must not be submerged"
    );
    assert_eq!(out_boundary.body.water_height, 0.0);

    let mut below_boundary = PlayerState::new(DVec3::new(0.5, 1.0 + h - 0.001, 0.5));
    below_boundary.attributes.gravity = 0.0;
    let out_below = tick(&mut fixture, &below_boundary, Keys::default(), 0.0, 0.0);
    assert!(
        out_below.body.in_water,
        "y < cell_bottom + H must be submerged"
    );
    assert!(out_below.body.water_height > 0.0);

    let eye_height = f64::from(Pose::Standing.player_dimensions().eye_height);
    let mut eye_at_boundary = PlayerState::new(DVec3::new(0.5, 1.0 + h - eye_height, 0.5));
    eye_at_boundary.attributes.gravity = 0.0;
    let out_eye_at = tick(&mut fixture, &eye_at_boundary, Keys::default(), 0.0, 0.0);
    assert!(
        !out_eye_at.body.eyes_in_water,
        "eye at exact boundary y == cell_bottom + H must not be submerged"
    );

    let mut eye_below = PlayerState::new(DVec3::new(0.5, 1.0 + h - eye_height - 0.001, 0.5));
    eye_below.attributes.gravity = 0.0;
    let out_eye_below = tick(&mut fixture, &eye_below, Keys::default(), 0.0, 0.0);
    assert!(
        out_eye_below.body.eyes_in_water,
        "eye below surface y < cell_bottom + H must be submerged"
    );

    let mut slab_fixture = TestFixture::new();
    slab_fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        slab_fixture.blocks.stone,
    );
    slab_fixture.world.set(
        BlockPos::new(0, 1, 0),
        slab_fixture.blocks.waterlogged_bottom_slab,
    );
    let on_slab = PlayerState::new(DVec3::new(0.5, 1.5, 0.5));
    let out_slab = tick(&mut slab_fixture, &on_slab, Keys::default(), 0.0, 0.0);
    assert!(
        out_slab.body.in_water,
        "standing on waterlogged bottom slab counts as in water"
    );
    assert!((out_slab.body.water_height - (1.0 + h - 1.5)).abs() < 1.0e-6);

    let mut stairs_fixture = TestFixture::new();
    stairs_fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        stairs_fixture.blocks.stone,
    );
    stairs_fixture.world.set(
        BlockPos::new(0, 1, 0),
        stairs_fixture.blocks.waterlogged_stairs,
    );
    let on_stairs = PlayerState::new(DVec3::new(0.5, 1.5, 0.25));
    let out_stairs = tick(&mut stairs_fixture, &on_stairs, Keys::default(), 0.0, 0.0);
    assert!(
        out_stairs.body.in_water,
        "waterlogged stairs must count as water"
    );
}

#[test]
fn flowing_water_applies_horizontal_current_push() {
    let mut fixture = TestFixture::new();
    fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(6, 0, 2),
        fixture.blocks.stone,
    );
    fixture
        .world
        .set(BlockPos::new(0, 1, 0), fixture.blocks.water);
    fixture
        .world
        .set(BlockPos::new(1, 1, 0), fixture.blocks.flowing_water[6]);
    fixture
        .world
        .set(BlockPos::new(2, 1, 0), fixture.blocks.flowing_water[5]);
    fixture
        .world
        .set(BlockPos::new(3, 1, 0), fixture.blocks.flowing_water[4]);

    let mut state = PlayerState::new(DVec3::new(1.5, 1.0, 0.5));
    for _ in 0..10 {
        state = tick(&mut fixture, &state, Keys::default(), 0.0, 0.0);
    }
    assert!(state.body.in_water);
    assert!(
        state.body.velocity.x > 0.01,
        "expected positive +X current push, got {:?}",
        state.body.velocity
    );
    assert!(
        state.body.position.x > 1.7,
        "expected player pushed in +X, got {}",
        state.body.position.x
    );
    assert!(state.body.velocity.z.abs() < 1.0e-9);

    let mut still = TestFixture::new();
    still.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        still.blocks.stone,
    );
    still.world.fill(
        BlockPos::new(-2, 1, -2),
        BlockPos::new(2, 1, 2),
        still.blocks.water,
    );
    let mut still_state = PlayerState::new(DVec3::new(0.5, 1.0, 0.5));
    for _ in 0..5 {
        still_state = tick(&mut still, &still_state, Keys::default(), 0.0, 0.0);
    }
    assert!(still_state.body.in_water);
    assert_eq!(still_state.body.velocity.x, 0.0);
    assert_eq!(still_state.body.velocity.z, 0.0);
}

#[test]
fn holding_jump_in_water_ascends_and_steps_onto_shore() {
    let mut deep = TestFixture::new();
    deep.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        deep.blocks.stone,
    );
    deep.world.fill(
        BlockPos::new(-2, 1, -2),
        BlockPos::new(2, 4, 2),
        deep.blocks.water,
    );
    let jump_keys = Keys {
        jump: true,
        ..Keys::default()
    };
    let mut asc = PlayerState::new(DVec3::new(0.5, 1.0, 0.5));
    for _ in 0..15 {
        asc = tick(&mut deep, &asc, jump_keys, 0.0, 0.0);
    }
    assert!(
        asc.body.position.y > 2.0 && asc.body.velocity.y > 0.05,
        "holding jump in water should ascend: pos={:?}, vel={:?}",
        asc.body.position,
        asc.body.velocity
    );

    let mut shore = TestFixture::new();
    shore.world.fill(
        BlockPos::new(-3, 0, -3),
        BlockPos::new(3, 0, 3),
        shore.blocks.stone,
    );
    shore.world.fill(
        BlockPos::new(-3, 1, -3),
        BlockPos::new(0, 1, 3),
        shore.blocks.water,
    );
    shore.world.fill(
        BlockPos::new(1, 1, -3),
        BlockPos::new(3, 1, 3),
        shore.blocks.stone,
    );
    let forward_jump = Keys {
        forward: true,
        jump: true,
        ..Keys::default()
    };
    let mut climber = PlayerState::new(DVec3::new(0.5, 1.4, 0.5));
    let mut stepped_out = false;
    for _ in 0..35 {
        climber = tick(&mut shore, &climber, forward_jump, -90.0, 0.0);
        if climber.body.position.x > 1.0 && climber.body.position.y >= 2.0 {
            stepped_out = true;
            break;
        }
    }
    assert!(
        stepped_out,
        "expected player to step onto shore ledge at y=2.0, x>1.0, ended at pos={:?}, vel={:?}",
        climber.body.position, climber.body.velocity
    );
}

#[test]
fn sprinting_underwater_enters_swimming_pose_and_propels_along_pitch() {
    let mut fixture = TestFixture::new();
    fixture.world.fill(
        BlockPos::new(-4, 0, -4),
        BlockPos::new(4, 0, 12),
        fixture.blocks.stone,
    );
    fixture.world.fill(
        BlockPos::new(-4, 1, -4),
        BlockPos::new(4, 8, 12),
        fixture.blocks.water,
    );

    let swim_keys = Keys {
        forward: true,
        sprint: true,
        ..Keys::default()
    };
    let mut state = PlayerState::new(DVec3::new(0.5, 3.0, 0.5));
    for _ in 0..6 {
        state = tick(&mut fixture, &state, swim_keys, 0.0, -45.0);
    }
    assert!(state.swimming, "sprinting underwater must enter swimming");
    assert_eq!(state.pose, Pose::Swimming);
    assert!(
        state.swim_amount > 0.0 && state.swim_amount <= 1.0,
        "swim_amount must ramp smoothly, got {}",
        state.swim_amount
    );
    assert!(
        state.body.position.y > 3.2 && state.body.velocity.y > 0.05,
        "looking up while swimming must propel upward: pos={:?}, vel={:?}",
        state.body.position,
        state.body.velocity
    );

    let peak_y = state.body.position.y;
    for _ in 0..10 {
        state = tick(&mut fixture, &state, swim_keys, 0.0, 45.0);
    }
    assert!(state.swimming);
    assert_eq!(state.pose, Pose::Swimming);
    assert!(
        state.body.position.y < peak_y - 0.5 && state.body.velocity.y < -0.05,
        "looking down while swimming must propel downward: peak={peak_y}, pos={:?}, vel={:?}",
        state.body.position,
        state.body.velocity
    );

    let before_exit_swim = state.swim_amount;
    for _ in 0..5 {
        state = tick(&mut fixture, &state, Keys::default(), 0.0, 0.0);
    }
    assert!(
        !state.swimming,
        "releasing movement must exit swimming state"
    );
    assert_eq!(state.pose, Pose::Standing);
    assert!(
        state.swim_amount < before_exit_swim,
        "swim_amount must decay after exiting swimming"
    );
}

#[test]
fn bubble_column_up_lifts_and_whirlpool_pulls_down() {
    let mut up_fixture = TestFixture::new();
    up_fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        up_fixture.blocks.stone,
    );
    up_fixture.world.fill(
        BlockPos::new(0, 1, 0),
        BlockPos::new(0, 5, 0),
        up_fixture.blocks.bubble_column_up,
    );
    let mut lifted = PlayerState::new(DVec3::new(0.5, 1.5, 0.5));
    lifted = tick(&mut up_fixture, &lifted, Keys::default(), 0.0, 0.0);
    assert!(
        lifted.body.velocity.y > 0.04,
        "upward bubble column must lift velocity.y on tick 1, got {}",
        lifted.body.velocity.y
    );
    for _ in 0..15 {
        lifted = tick(&mut up_fixture, &lifted, Keys::default(), 0.0, 0.0);
    }
    assert!(
        lifted.body.position.y > 4.0,
        "upward bubble column must lift player upward, got y={}",
        lifted.body.position.y
    );

    let mut down_fixture = TestFixture::new();
    down_fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        down_fixture.blocks.stone,
    );
    down_fixture.world.fill(
        BlockPos::new(0, 1, 0),
        BlockPos::new(0, 5, 0),
        down_fixture.blocks.bubble_column_down,
    );
    let mut still_fixture = TestFixture::new();
    still_fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 2),
        still_fixture.blocks.stone,
    );
    still_fixture.world.fill(
        BlockPos::new(0, 1, 0),
        BlockPos::new(0, 5, 0),
        still_fixture.blocks.water,
    );
    let mut still = PlayerState::new(DVec3::new(0.5, 4.0, 0.5));
    let mut dragged = PlayerState::new(DVec3::new(0.5, 4.0, 0.5));
    for _ in 0..20 {
        still = tick(&mut still_fixture, &still, Keys::default(), 0.0, 0.0);
        dragged = tick(&mut down_fixture, &dragged, Keys::default(), 0.0, 0.0);
    }
    assert!(
        dragged.body.position.y < still.body.position.y - 1.5,
        "whirlpool bubble column must pull player down much faster than still water, got dragged={} still={}",
        dragged.body.position.y,
        still.body.position.y
    );
    assert!(
        dragged.body.velocity.y < -0.1,
        "whirlpool velocity.y must stay strongly negative, got {}",
        dragged.body.velocity.y
    );
}

#[test]
fn depth_strider_and_dolphins_grace_scale_water_drag() {
    let run_walk = |efficiency: f64, dolphins_grace: bool| -> f64 {
        let mut fixture = TestFixture::new();
        fixture.world.fill(
            BlockPos::new(-2, 0, -2),
            BlockPos::new(2, 0, 20),
            fixture.blocks.stone,
        );
        fixture.world.fill(
            BlockPos::new(-2, 1, -2),
            BlockPos::new(2, 3, 20),
            fixture.blocks.water,
        );
        let mut state = PlayerState::new(DVec3::new(0.5, 1.0, 0.5));
        state.attributes.water_movement_efficiency = efficiency;
        state.effects.dolphins_grace = dolphins_grace;
        let forward = Keys {
            forward: true,
            ..Keys::default()
        };
        for _ in 0..35 {
            state = tick(&mut fixture, &state, forward, 0.0, 0.0);
        }
        state.body.position.z - 0.5
    };

    let base = run_walk(0.0, false);
    let ds1 = run_walk(MotionAttributes::depth_strider_efficiency(1), false);
    let ds2 = run_walk(MotionAttributes::depth_strider_efficiency(2), false);
    let ds3 = run_walk(MotionAttributes::depth_strider_efficiency(3), false);
    let dolphin = run_walk(0.0, true);

    assert!(
        base < ds1 && ds1 < ds2 && ds2 < ds3,
        "depth strider must monotonically increase underwater speed: base={base}, ds1={ds1}, ds2={ds2}, ds3={ds3}"
    );
    assert!(
        dolphin > base * 2.5,
        "dolphin's grace (0.96 drag) must dramatically increase water speed: base={base}, dolphin={dolphin}"
    );

    let decay_factor = |efficiency: f64, dolphins_grace: bool, sprint: bool| -> f64 {
        let mut fixture = TestFixture::new();
        fixture.world.fill(
            BlockPos::new(-2, 0, -2),
            BlockPos::new(2, 0, 4),
            fixture.blocks.stone,
        );
        fixture.world.fill(
            BlockPos::new(-2, 1, -2),
            BlockPos::new(2, 3, 4),
            fixture.blocks.water,
        );
        let mut state = PlayerState::new(DVec3::new(0.5, 1.0, 0.5));
        state.body.flags.on_ground = true;
        state.body.velocity.z = 1.0;
        state.attributes.water_movement_efficiency = efficiency;
        state.effects.dolphins_grace = dolphins_grace;
        state.sprint0 = sprint;
        let out = tick(&mut fixture, &state, Keys::default(), 0.0, 0.0);
        out.body.velocity.z
    };

    assert!((decay_factor(0.0, false, false) - f64::from(0.8_f32)).abs() < 1.0e-5);
    assert!((decay_factor(1.0, false, false) - f64::from(0.546_000_06_f32)).abs() < 1.0e-5);
    assert!((decay_factor(0.0, true, false) - f64::from(0.96_f32)).abs() < 1.0e-5);
}

#[test]
fn underwater_one_block_tunnel_resumes_sprint_swim_after_pause() {
    let mut fixture = TestFixture::new();
    fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 12),
        fixture.blocks.stone,
    );
    fixture.world.fill(
        BlockPos::new(-2, 1, -2),
        BlockPos::new(2, 1, 12),
        fixture.blocks.water,
    );
    fixture.world.fill(
        BlockPos::new(-2, 2, -2),
        BlockPos::new(2, 2, 12),
        fixture.blocks.stone,
    );

    let mut state = PlayerState::new(DVec3::new(0.5, 1.0, 0.5));
    state.pose = Pose::Swimming;
    state.swimming = true;
    state.sprint0 = true;

    for _ in 0..3 {
        state = tick(&mut fixture, &state, Keys::default(), 0.0, 0.0);
    }
    assert!(state.body.in_water, "player must remain in water");
    assert!(
        state.body.eyes_in_water,
        "player eyes must remain submerged in 1-block water tunnel"
    );
    assert!(!state.swimming, "pausing movement must exit swimming state");
    assert_eq!(
        state.pose,
        Pose::Swimming,
        "1-block ceiling must keep Pose::Swimming"
    );

    let z_after_pause = state.body.position.z;
    let resume = Keys {
        forward: true,
        sprint: true,
        ..Keys::default()
    };
    for _ in 0..5 {
        state = tick(&mut fixture, &state, resume, 0.0, 0.0);
    }
    assert!(
        state.sprint0,
        "player must be able to resume sprinting inside a 1-block underwater tunnel"
    );
    assert!(
        state.swimming,
        "player must re-enter swimming state inside a 1-block underwater tunnel"
    );
    assert_eq!(state.pose, Pose::Swimming);
    assert!(
        state.body.position.z - z_after_pause > 0.2,
        "underwater tunnel swim must not be slowed by crawl speed, moved dz={}",
        state.body.position.z - z_after_pause
    );

    let mut dry_fixture = TestFixture::new();
    dry_fixture.world.fill(
        BlockPos::new(-2, 0, -2),
        BlockPos::new(2, 0, 12),
        dry_fixture.blocks.stone,
    );
    dry_fixture.world.fill(
        BlockPos::new(-2, 2, -2),
        BlockPos::new(2, 2, 12),
        dry_fixture.blocks.stone,
    );
    let mut dry = PlayerState::new(DVec3::new(0.5, 1.0, 0.5));
    dry.pose = Pose::Swimming;
    dry = tick(&mut dry_fixture, &dry, Keys::default(), 0.0, 0.0);
    for _ in 0..5 {
        dry = tick(&mut dry_fixture, &dry, resume, 0.0, 0.0);
    }
    assert!(
        !dry.sprint0,
        "crawling under a dry 1-block ceiling must still block sprinting"
    );
}

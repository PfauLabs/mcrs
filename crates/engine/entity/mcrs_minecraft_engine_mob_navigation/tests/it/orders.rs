use bevy_app::FixedUpdate;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Command;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_entity::BodyRotation;
use mcrs_minecraft_engine_entity::EntityTeleported;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::EntityTeleportChange;
use mcrs_minecraft_engine_entity_motion::EntityTeleportRequest;
use mcrs_minecraft_engine_entity_motion::TeleportBodyYaw;
use mcrs_minecraft_engine_entity_motion::TeleportRefusal;
use mcrs_minecraft_engine_entity_motion::TeleportVelocity;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_mob_navigation::PathAnswer;
use mcrs_minecraft_engine_mob_navigation::PathBudget;
use mcrs_minecraft_engine_mob_navigation::PathOrderRequest;
use mcrs_minecraft_engine_mob_navigation::PathQuery;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_tick::PaceEdit;
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::MoveFlags;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_path::PathStatus;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

const DAMAGE: Id<DamageType> = Id::checked(0, 8).expect("an id");

const PLAYER: PathTarget = PathTarget::Entity(Errands::PLAYER);

fn end_of(errands: &mut Errands, pig: Entity) -> Progress {
    errands.run_until_the_order_ends(pig, 1000);
    errands.progress(pig).unwrap_or_default()
}

fn order_with_length(errands: &mut Errands, pig: Entity, target: PathTarget, length: u32) {
    let mut order = PathOrder::to(target);
    order.length = Some(length);
    errands.go(pig, order);
}

#[test]
fn src_001_the_follow_range_is_the_search_length_of_an_order_without_one() {
    for (range, end) in [
        (16.0, Progress::Unreachable(PathFailure::SearchLimit)),
        (32.0, Progress::Arrived),
    ] {
        let mut errands = Errands::new(1);
        let pig = errands.pig(1, [0, 0, 0]);
        errands.set_attribute(pig, Attribute::FollowRange, range);
        errands.order(pig, Errands::to([24, 0, 0]), 1);
        assert_eq!(end_of(&mut errands, pig), end, "follow range {range}");
    }
}

#[test]
fn ord_001_the_length_of_an_order_replaces_the_follow_range_and_finds_the_way_around_a_house() {
    for (length, end) in [
        (32, Progress::Unreachable(PathFailure::SearchLimit)),
        (48, Progress::Arrived),
    ] {
        let mut errands = Errands::new(1);
        let stone = errands.blocks.stone;
        errands.fill([3, 0, -5], [13, 2, 5], stone).unwrap();
        let pig = errands.pig(1, [0, 0, 0]);
        order_with_length(&mut errands, pig, Errands::to([16, 0, 0]), length);
        assert_eq!(end_of(&mut errands, pig), end, "length {length}");
    }
}

#[test]
fn src_006_a_mob_in_a_closed_pen_has_no_way() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([-3, 0, -3], [3, 1, 3], stone).unwrap();
    errands
        .fill([-2, 0, -2], [2, 1, 2], BlockStateId::AIR)
        .unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, Errands::to([8, 0, 0]), 0);
    assert_eq!(
        end_of(&mut errands, pig),
        Progress::Unreachable(PathFailure::NoWay)
    );
}

#[test]
fn ord_002_a_player_that_leaves_during_the_chase_is_gone() {
    let mut errands = Errands::new(1);
    let player = errands.player([12, 0, 0]);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, PLAYER, 1);
    errands.steps(20);
    errands.scene.app.world_mut().despawn(player);
    assert_eq!(
        end_of(&mut errands, pig),
        Progress::Unreachable(PathFailure::TargetGone)
    );
}

#[test]
fn ord_002_a_mob_arrives_on_the_ground_below_a_player_that_flies() {
    let mut errands = Errands::new(1);
    errands.player([8, 10, 0]);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, PLAYER, 1);
    assert_eq!(end_of(&mut errands, pig), Progress::Arrived);
}

#[test]
fn ord_003_an_order_with_a_smaller_reach_walks_on_to_that_reach() {
    let mut errands = Errands::new(1);
    errands.player([13, 0, 0]);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, PLAYER, 8);
    errands.steps(16);
    errands.order(pig, PLAYER, 1);
    assert_eq!(end_of(&mut errands, pig), Progress::Arrived);
    assert!(errands.position(pig).unwrap().x > 11.5);
}

#[test]
fn ord_007_a_mob_on_honey_below_a_step_hears_stuck_while_the_player_moves() {
    let mut errands = Errands::new(1);
    let (honey, stone) = (errands.blocks.honey, errands.blocks.stone);
    errands.fill([-6, -1, -6], [3, -1, 6], honey).unwrap();
    errands.fill([4, 0, -20], [16, 0, 20], stone).unwrap();
    let player = errands.player([10, 1, 0]);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(5);
    errands.order(pig, PLAYER, 1);
    let stuck = (0..2000).find(|tick| {
        let z = f64::from((tick / 5) % 12) - 5.5;
        errands.move_to(player, DVec3::new(10.5, f64::from(FLOOR) + 1.0, z));
        errands.step();
        errands.progress(pig) == Some(Progress::Stuck)
    });
    assert!(stuck.is_some_and(|tick| tick < 400), "{stuck:?}");
}

#[test]
fn ord_008_a_hit_that_knocks_a_mob_off_a_platform_makes_it_take_the_stairs() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([0, 0, 0], [20, 2, 4], stone).unwrap();
    errands.fill([-1, 0, 0], [-1, 1, 4], stone).unwrap();
    errands.fill([-2, 0, 0], [-2, 0, 4], stone).unwrap();
    let pig = errands.pig(1, [1, 3, 0]);
    order_with_length(&mut errands, pig, Errands::to([14, 3, 0]), 64);
    errands.steps(40);
    let before = errands.position(pig).unwrap();
    assert!(before.x > 5.0, "{before}");
    errands.scene.velocity_mut(pig).expect("a body").0 += DVec3::new(0.0, 0.4, -0.6);
    let visited = errands.run_until_the_order_ends(pig, 1000);
    assert!(
        visited.iter().any(|at| at.y == FLOOR),
        "the hit knocks the pig to the ground: {visited:?}"
    );
    assert!(
        visited.iter().any(|at| at.x == -2),
        "the pig walks back to the stairs: {visited:?}"
    );
    assert_eq!(errands.progress(pig), Some(Progress::Arrived));
}

#[test]
fn ord_008_a_mob_moved_behind_a_wall_walks_around_it() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([-4, 0, 5], [16, 2, 5], stone).unwrap();
    errands.player([12, 0, 0]);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(5);
    order_with_length(&mut errands, pig, PLAYER, 64);
    errands.steps(30);
    let before = errands.position(pig).unwrap();
    errands.move_to(pig, before.with_z(8.5));
    let visited = errands.run_until_the_order_ends(pig, 1000);
    assert_eq!(errands.progress(pig), Some(Progress::Arrived));
    assert!(
        visited.iter().any(|at| at.z == 5),
        "the pig passes the end of the wall: {visited:?}"
    );
}

#[test]
fn ord_008_a_mob_moved_to_another_tower_does_not_walk_off_the_edge() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([0, 0, 0], [20, 9, 2], stone).unwrap();
    errands.fill([0, 0, 14], [20, 9, 20], stone).unwrap();
    let pig = errands.pig(1, [1, 10, 1]);
    errands.steps(5);
    order_with_length(&mut errands, pig, Errands::to([14, 10, 1]), 48);
    errands.steps(30);
    let before = errands.position(pig).unwrap();
    errands.move_to(pig, before.with_z(17.5));
    let visited = errands.run_until_the_order_ends(pig, 1000);
    assert!(
        visited.iter().all(|at| at.y >= FLOOR + 10),
        "the pig stays on the tower: {visited:?}"
    );
    assert_eq!(
        errands.progress(pig),
        Some(Progress::Unreachable(PathFailure::NoWay))
    );
}

#[test]
fn mal_002_the_path_costs_of_a_mob_let_it_take_the_water() {
    let costs = [(PathType::Water, 0.0), (PathType::WaterBorder, 0.0)];
    let mut errands = Errands::new(1);
    let water = errands.blocks.water;
    errands.fill([3, -1, -14], [4, -1, 1], water).unwrap();
    errands.fill([3, -1, 5], [4, -1, 14], water).unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    let world = errands.scene.app.world_mut();
    world.entity_mut(pig).insert(MalusTable::new(costs));
    errands.order(pig, Errands::to([7, 0, 0]), 0);
    let visited = errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.progress(pig), Some(Progress::Arrived));
    assert!(visited.iter().any(|at| at.y < FLOOR), "{visited:?}");
}

#[test]
fn req_004_a_node_in_a_cauldron_moves_up_and_a_mob_on_the_floor_never_reaches_it() {
    for (state, end) in [
        (BlockStateId::AIR, Progress::Arrived),
        (Errands::new(1).blocks.cauldron, Progress::Stuck),
    ] {
        let mut errands = Errands::new(1);
        let stone = errands.blocks.stone;
        errands.fill([-1, 0, -1], [8, 1, 1], stone).unwrap();
        errands
            .fill([0, 0, 0], [7, 1, 0], BlockStateId::AIR)
            .unwrap();
        errands.fill([3, 0, 0], [3, 0, 0], state).unwrap();
        let pig = errands.pig(1, [0, 0, 0]);
        errands.order(pig, Errands::to([7, 0, 0]), 0);
        assert_eq!(end_of(&mut errands, pig), end);
    }
}

#[test]
fn ord_006_the_search_of_a_dead_mob_takes_no_place_and_the_first_search_ignores_the_budget() {
    let mut errands = Errands::new(1);
    errands
        .scene
        .app
        .insert_resource(PathBudget { nodes_per_tick: 1 });
    let dead = errands.pig(1, [0, 0, 6]);
    let pig = errands.pig(2, [0, 0, 0]);
    errands.steps(4);
    let hit = Hit::new(1000.0, DamageSource::of(DAMAGE));
    errands.scene.hit(dead, hit).unwrap();
    errands.steps(2);
    errands.order(dead, Errands::to([6, 0, 6]), 0);
    errands.order(pig, Errands::to([6, 0, 0]), 0);
    errands.steps(6);
    assert!(errands.position(pig).unwrap().x > 0.6);
}

#[test]
fn ord_006_the_longest_wait_comes_before_the_lower_uuid() {
    let mut errands = Errands::new(1);
    errands
        .scene
        .app
        .insert_resource(PathBudget { nodes_per_tick: 1 });
    let row = |errands: &mut Errands, key: u32, z: i32| -> Vec<Entity> {
        (0..8)
            .map(|index| errands.pig(key + index as u32, [index * 3 - 12, 0, z]))
            .collect()
    };
    let late = row(&mut errands, 1, 0);
    let early = row(&mut errands, 100, 10);
    errands.steps(4);
    for (pigs, z) in [(&early, 13), (&late, 3)] {
        for (index, &pig) in pigs.iter().enumerate() {
            errands.order(pig, Errands::to([index as i32 * 3 - 12, 0, z]), 0);
        }
        errands.steps(2);
    }
    let mut moved = Vec::new();
    for _ in 0..30 {
        for &pig in early.iter().chain(&late) {
            let z = errands.position(pig).unwrap().z;
            let start = if early.contains(&pig) { 10.5 } else { 0.5 };
            if z != start && !moved.contains(&pig) {
                moved.push(pig);
            }
        }
        errands.step();
    }
    assert_eq!(moved.len(), 16, "each pig gets its search");
    let (first, _) = moved.split_at(early.len());
    assert!(
        first.iter().all(|pig| early.contains(pig)),
        "{first:?} before {early:?}"
    );
}

#[test]
fn nod_003_a_mob_with_the_step_height_2_climbs_two_blocks() {
    for (height, end) in [
        (0.6, Progress::Unreachable(PathFailure::SearchLimit)),
        (2.0, Progress::Arrived),
    ] {
        let mut errands = Errands::new(1);
        let stone = errands.blocks.stone;
        errands.fill([3, 0, -24], [12, 1, 24], stone).unwrap();
        let pig = errands.pig(1, [0, 0, 0]);
        errands.set_attribute(pig, Attribute::StepHeight, height);
        errands.order(pig, Errands::to([6, 2, 0]), 0);
        assert_eq!(end_of(&mut errands, pig), end, "step height {height}");
    }
}

#[test]
fn req_001_a_mob_in_deep_water_searches_before_it_touches_the_ground() {
    for (state, moves) in [
        (BlockStateId::AIR, false),
        (Errands::new(1).blocks.water, true),
    ] {
        let mut errands = Errands::new(1);
        errands.fill([-3, 0, -3], [6, 9, 3], state).unwrap();
        let pig = errands.pig(1, [0, 8, 0]);
        errands.order(pig, Errands::to([4, 0, 0]), 0);
        errands.steps(6);
        let at = errands.position(pig).unwrap();
        assert!(
            at.y > f64::from(FLOOR) + 1.0,
            "still above the ground: {at}"
        );
        assert_eq!(at.x != 0.5, moves, "{at}");
    }
}

#[test]
fn rcp_001_only_a_new_change_of_a_shape_makes_the_mob_search_again() {
    for shape_change_before in [false, true] {
        let mut errands = Errands::new(1);
        let (stone, water) = (errands.blocks.stone, errands.blocks.water);
        let pig = errands.pig(1, [0, 0, 0]);
        errands.steps(30);
        order_with_length(&mut errands, pig, Errands::to([14, 0, 0]), 48);
        errands.steps(4);
        if shape_change_before {
            errands.fill([3, 0, 4], [3, 0, 4], stone).unwrap();
        }
        errands.steps(4);
        errands.fill([9, 0, 0], [9, 0, 0], water).unwrap();
        let visited = errands.run_until_the_order_ends(pig, 400);
        assert_eq!(errands.progress(pig), Some(Progress::Arrived));
        assert!(
            visited.contains(&BlockPos::new(9, FLOOR, 0)),
            "water has no collision shape: {visited:?}"
        );
    }
}

#[test]
fn typ_004_a_mob_of_twice_the_size_does_not_plan_a_way_through_a_gap_of_one_block() {
    for (scale, end) in [
        (1.0, Progress::Arrived),
        (2.0, Progress::Unreachable(PathFailure::NoWay)),
    ] {
        let mut errands = Errands::new(1);
        let stone = errands.blocks.stone;
        errands.fill([-3, 0, -3], [4, 2, 3], stone).unwrap();
        errands
            .fill([-2, 0, -2], [3, 2, 2], BlockStateId::AIR)
            .unwrap();
        errands
            .fill([4, 0, 0], [4, 2, 0], BlockStateId::AIR)
            .unwrap();
        let pig = errands.pig(1, [0, 0, 0]);
        errands.set_attribute(pig, Attribute::Scale, scale);
        errands.steps(4);
        errands.order(pig, Errands::to([8, 0, 0]), 1);
        assert_eq!(end_of(&mut errands, pig), end, "scale {scale}");
    }
}

#[test]
fn ord_002_a_mob_walks_to_a_dropped_item() {
    let mut errands = Errands::new(1);
    let item = errands.scene.spawn(
        EntityId(2),
        EntityUuid::from_u128(2),
        BodyStart::new(BodyState {
            position: Errands::block([8, 0, 0]).bottom_centre(),
            ..BodyState::default()
        }),
        EntityType::Item,
    );
    errands
        .scene
        .app
        .world_mut()
        .entity_mut(item)
        .remove::<Mob>();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, PathTarget::Entity(EntityUuid::from_u128(2)), 1);
    assert_eq!(end_of(&mut errands, pig), Progress::Arrived);
}

#[test]
fn ord_006_a_mob_that_cannot_turn_takes_no_place_in_the_budget() {
    let mut errands = Errands::new(1);
    errands
        .scene
        .app
        .insert_resource(PathBudget { nodes_per_tick: 1 });
    let rigid = errands.pig(1, [0, 0, 6]);
    let pig = errands.pig(2, [0, 0, 0]);
    errands.steps(4);
    errands
        .scene
        .app
        .world_mut()
        .entity_mut(rigid)
        .remove::<BodyRotation>();
    errands.order(rigid, Errands::to([6, 0, 6]), 0);
    errands.order(pig, Errands::to([6, 0, 0]), 0);
    assert_eq!(end_of(&mut errands, pig), Progress::Arrived);
}

fn set_pace(errands: &mut Errands, edit: PaceEdit) {
    let mut pace = TickPace::new(20);
    pace.edit(edit);
    pace.begin_tick();
    errands.scene.app.insert_resource(pace.state());
}

#[test]
fn rcp_003_a_block_placed_while_the_ticks_are_frozen_changes_the_path_after_the_freeze() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(30);
    order_with_length(&mut errands, pig, Errands::to([14, 0, 0]), 48);
    errands.steps(6);
    set_pace(&mut errands, PaceEdit::Freeze);
    errands.steps(3);
    errands.fill([7, 0, -4], [7, 1, 4], stone).unwrap();
    errands.steps(3);
    set_pace(&mut errands, PaceEdit::Unfreeze);
    let visited = errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.progress(pig), Some(Progress::Arrived));
    assert!(
        visited.iter().all(|at| at.x != 6 || at.z != 0),
        "the pig turns before it comes to the wall: {visited:?}"
    );
}

#[test]
fn ord_009_the_last_of_two_plugins_that_order_one_mob_in_a_tick_moves_it_in_that_tick() {
    #[derive(Resource, Default, Debug, PartialEq)]
    struct Heard(Vec<Progress>);
    fn go_to<const X: i32>(mut mobs: Query<&mut Navigation>, mut heard: ResMut<Heard>) {
        for mut navigation in &mut mobs {
            let id = navigation.go(PathOrder::to(Errands::to([X, 0, 0])));
            heard.0.push(navigation.progress(id));
        }
    }
    let mut errands = Errands::new(1);
    errands.scene.app.init_resource::<Heard>().add_systems(
        FixedUpdate,
        (go_to::<9>, go_to::<-9>).chain().in_set(MobSet::Order),
    );
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(10);
    let world = errands.scene.app.world();
    assert_eq!(world.resource::<Heard>().0, [Progress::Running; 20]);
    let order = world.get::<Navigation>(pig).and_then(Navigation::order);
    assert_eq!(
        order.map(|(_, order)| order.target),
        Some(Errands::to([-9, 0, 0]))
    );
    assert!(errands.position(pig).unwrap().x < 0.5);
}

#[test]
fn ord_010_a_mob_that_loses_its_navigation_in_a_jump_stands_still() {
    let mut errands = Errands::new(1);
    let stone = errands.blocks.stone;
    errands.fill([3, 0, -4], [9, 0, 4], stone).unwrap();
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, Errands::to([7, 1, 0]), 0);
    let jumps = |errands: &Errands| {
        let world = errands.scene.app.world();
        world.get::<Steering>(pig).unwrap().jump
    };
    assert!((0..100).any(|_| {
        errands.step();
        jumps(&errands)
    }));
    let world = errands.scene.app.world_mut();
    world.entity_mut(pig).remove::<Navigation>();
    world.flush();
    assert!(!world.entity(pig).contains::<MobControl>());
    errands.steps(20);
    let rested = errands.position(pig);
    for _ in 0..20 {
        errands.step();
        assert_eq!(errands.position(pig), rested);
    }
}

#[test]
fn ord_010_a_mob_without_ai_does_not_follow_an_order() {
    let mut errands = Errands::new(1);
    let start = BodyStart {
        travel: TravelState::Closed,
        ..BodyStart::new(BodyState {
            position: Errands::block([0, 0, 0]).bottom_centre(),
            flags: MoveFlags {
                on_ground: true,
                ..MoveFlags::default()
            },
            ..BodyState::default()
        })
    };
    let pig = errands.scene.spawn(
        EntityId(1),
        EntityUuid::from_u128(1),
        start,
        EntityType::Pig,
    );
    let world = errands.scene.app.world_mut();
    world.entity_mut(pig).insert(Navigation::default());
    world.flush();
    let before = errands.scene.orientation(pig);
    errands.order(pig, Errands::to([-5, 0, -5]), 0);
    errands.steps(150);
    assert_eq!(errands.scene.orientation(pig), before);
    assert_eq!(errands.progress(pig), Some(Progress::Running));
}

#[test]
fn ord_002_an_entity_that_misses_a_part_of_a_walk_keeps_no_order() {
    type Make = fn(&mut Errands) -> Entity;
    let cases: [(&str, Make); 4] = [
        ("no body", |errands| {
            let world = errands.scene.app.world_mut();
            world.spawn(Navigation::default()).id()
        }),
        ("no path walk", pig_without::<PathWalk>),
        ("no mob control", pig_without::<MobControl>),
        ("no steering", pig_without::<Steering>),
    ];
    for (case, make) in cases {
        let mut errands = Errands::new(1);
        let mob = make(&mut errands);
        errands.order(mob, Errands::to([5, 0, 0]), 0);
        assert_eq!(errands.progress(mob), Some(Progress::Running), "{case}");
        errands.step();
        assert_eq!(errands.progress(mob), None, "{case}");
    }
}

#[test]
fn a_teleport_moves_a_walking_mob_and_drops_its_order() {
    let mut errands = Errands::new(1);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.order(pig, Errands::to([7, 0, 0]), 0);
    errands.steps(10);
    let position = Errands::block([-3, 0, 2]).bottom_centre();
    let outcome = EntityTeleportRequest {
        entity: pig,
        position,
        rotation: Rotation::new(90.0, 0.0),
        body_yaw: TeleportBodyYaw::FollowRotation,
        velocity: TeleportVelocity::Set(DVec3::ZERO),
    }
    .apply(errands.scene.app.world_mut());
    assert_eq!(outcome, Ok(()));
    let order = errands.scene.app.world().get::<Navigation>(pig);
    assert_eq!(order.and_then(Navigation::order), None);
    errands.steps(20);
    assert_eq!(errands.position(pig), Some(position));
}

#[test]
fn a_cancelled_teleport_leaves_the_mob_where_it_was() {
    #[derive(Resource, Default)]
    struct Teleports(u32);
    #[derive(Resource, Default)]
    struct Seen(Vec<EntityTeleportChange>);

    let mut errands = Errands::new(1);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(4);
    errands
        .scene
        .app
        .init_resource::<Teleports>()
        .init_resource::<Seen>()
        .add_observer(
            |mut change: On<EntityTeleportChange>, mut seen: ResMut<Seen>| {
                seen.0.push(*change.event());
                change.event_mut().cancelled = true;
            },
        )
        .add_observer(|_: On<EntityTeleported>, mut teleports: ResMut<Teleports>| teleports.0 += 1);
    let before = errands.scene.app.world().get::<Transform>(pig).copied();
    let to = Transform {
        translation: Errands::block([-3, 0, 2]).bottom_centre(),
        rotation: Rotation::new(90.0, 0.0),
    };
    let outcome = EntityTeleportRequest {
        entity: pig,
        position: to.translation,
        rotation: to.rotation,
        body_yaw: TeleportBodyYaw::FollowRotation,
        velocity: TeleportVelocity::Set(DVec3::ZERO),
    }
    .apply(errands.scene.app.world_mut());
    let world = errands.scene.app.world();
    assert_eq!(outcome, Err(TeleportRefusal::Cancelled));
    assert_eq!(world.get::<Transform>(pig).copied(), before);
    assert_eq!(world.resource::<Teleports>().0, 0);
    let shown = before.map(|from| EntityTeleportChange {
        entity: pig,
        from,
        to,
        cancelled: false,
    });
    assert_eq!(world.resource::<Seen>().0, Vec::from_iter(shown));
}

#[test]
fn an_observer_redirects_a_teleport() {
    #[derive(Resource, Default)]
    struct Arrivals(Vec<Option<Transform>>);

    let mut errands = Errands::new(1);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(4);
    let redirected = Transform {
        translation: Errands::block([4, 0, 1]).bottom_centre(),
        rotation: Rotation::new(-45.0, 0.0),
    };
    errands
        .scene
        .app
        .init_resource::<Arrivals>()
        .add_observer(move |mut change: On<EntityTeleportChange>| {
            change.event_mut().to = redirected;
        })
        .add_observer(
            |teleported: On<EntityTeleported>,
             entities: Query<&Transform>,
             mut arrivals: ResMut<Arrivals>| {
                arrivals
                    .0
                    .push(entities.get(teleported.entity).ok().copied());
            },
        );
    let outcome = EntityTeleportRequest {
        entity: pig,
        position: Errands::block([-3, 0, 2]).bottom_centre(),
        rotation: Rotation::new(90.0, 0.0),
        body_yaw: TeleportBodyYaw::FollowRotation,
        velocity: TeleportVelocity::Set(DVec3::ZERO),
    }
    .apply(errands.scene.app.world_mut());
    let world = errands.scene.app.world();
    assert_eq!(outcome, Ok(()));
    assert_eq!(world.get::<Transform>(pig).copied(), Some(redirected));
    assert_eq!(
        world.get::<BodyRotation>(pig).map(|held| held.body_yaw),
        Some(redirected.rotation.yaw())
    );
    assert_eq!(world.resource::<Arrivals>().0, [Some(redirected)]);
}

fn pig_without<T: Component>(errands: &mut Errands) -> Entity {
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(4);
    errands.scene.app.world_mut().entity_mut(pig).remove::<T>();
    pig
}

#[test]
fn ord_009_the_last_word_wins_over_each_order_and_waits_while_the_ticks_are_frozen() {
    let mut errands = Errands::new(1);
    errands.scene.app.add_systems(
        FixedUpdate,
        (
            (|mut mobs: Query<&mut Navigation>| {
                for mut navigation in &mut mobs {
                    navigation.go(PathOrder::to(Errands::to([9, 0, 0])));
                }
            })
            .in_set(MobSet::Order),
            (|mut mobs: Query<&mut Navigation>| {
                for mut navigation in &mut mobs {
                    navigation.stop();
                }
            })
            .in_set(MobSet::Override),
        ),
    );
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(10);
    assert_eq!(errands.progress(pig), Some(Progress::Idle));
    assert_eq!(errands.position(pig).unwrap().x, 0.5);
    set_pace(&mut errands, PaceEdit::Freeze);
    errands.order(pig, Errands::to([5, 0, 0]), 0);
    errands.steps(5);
    assert_eq!(errands.progress(pig), Some(Progress::Running));
}

#[derive(Resource, Default)]
struct Asked(Vec<PathTarget>);

#[test]
fn an_observer_refuses_or_changes_an_order_before_its_search() {
    let (first, second) = (Errands::to([12, 0, 0]), Errands::to([0, 0, 12]));
    let other = Errands::to([-12, 0, 0]);
    let refused = Progress::Unreachable(PathFailure::Refused);
    for (redirect, cancel, end, goal) in [
        (false, false, Progress::Arrived, Some(second)),
        (true, false, Progress::Arrived, Some(other)),
        (false, true, refused, None),
        (true, true, refused, None),
    ] {
        let mut errands = Errands::new(1);
        let world = errands.scene.app.world_mut();
        world.init_resource::<Asked>();
        world.add_observer(
            move |mut request: On<PathOrderRequest>, mut asked: ResMut<Asked>| {
                asked.0.push(request.order.target);
                if request.order.target == second {
                    if redirect {
                        request.event_mut().order.target = other;
                    }
                    request.event_mut().cancelled = cancel;
                }
            },
        );
        let row = format!("redirect {redirect}, cancel {cancel}");
        let pig = errands.pig(1, [0, 0, 0]);
        errands.order(pig, first, 1);
        errands.steps(10);
        errands.order(pig, first, 1);
        errands.steps(1);
        errands.order(pig, second, 1);
        errands.step();
        let asked = &errands.scene.app.world().resource::<Asked>().0;
        assert_eq!(asked, &[first, second], "{row}");
        let walk = errands.scene.app.world().get::<PathWalk>(pig).unwrap();
        assert_eq!(walk.path().is_none(), cancel, "{row}");
        errands.steps(10);
        let rest = errands.position(pig);
        errands.steps(10);
        assert_eq!(errands.position(pig) == rest, cancel, "{row}");
        assert_eq!(end_of(&mut errands, pig), end, "{row}");
        if let Some(PathTarget::Block(goal)) = goal {
            let off = errands.position(pig).unwrap() - goal.as_dvec3();
            assert!(off.with_y(0.0).length() < 2.5, "{row}: {off}");
        }
    }
}

#[test]
fn ord_012_a_query_takes_what_the_walks_leave_and_does_not_move_the_mob() {
    for (budget, penned, despawned, answer) in [
        (1, false, false, Ok(PathStatus::Reached)),
        (257, false, false, Ok(PathStatus::Reached)),
        (1, true, false, Ok(PathStatus::NoWay)),
        (1, false, true, Err(PathFailure::NoNavigation)),
    ] {
        let mut errands = Errands::new(1);
        errands.scene.app.insert_resource(PathBudget {
            nodes_per_tick: budget,
        });
        if penned {
            let stone = errands.blocks.stone;
            errands.fill([-3, 0, -3], [3, 1, 3], stone).unwrap();
            errands
                .fill([-2, 0, -2], [2, 1, 2], BlockStateId::AIR)
                .unwrap();
        }
        let asked = errands.pig(1, [0, 0, 0]);
        let walker = errands.pig(2, [0, 0, 6]);
        errands.steps(4);
        let before = errands.position(asked).unwrap();
        errands.order(walker, Errands::to([6, 0, 6]), 0);
        let order = PathOrder::to(Errands::to([8, 0, 0]));
        let mut ask = |mob| {
            let query = PathQuery { mob, order };
            errands.scene.app.world_mut().spawn(query).id()
        };
        let (older, younger) = (ask(asked), ask(walker));
        errands.step();
        let world = errands.scene.app.world_mut();
        assert!(world.get::<PathWalk>(walker).unwrap().path().is_some());
        assert_eq!(world.get::<PathAnswer>(older).is_some(), budget > 1);
        assert_eq!(world.get::<PathAnswer>(younger), None);
        if despawned {
            world.despawn(asked);
        }
        if budget == 1 {
            errands.step();
        }
        let world = errands.scene.app.world_mut();
        let found = world.get::<PathAnswer>(older).unwrap();
        assert_eq!(
            found.0.as_ref().map(|path| &path.status),
            answer.as_ref(),
            "budget {budget}"
        );
        if despawned {
            continue;
        }
        assert_eq!(world.get::<PathAnswer>(younger), None);
        world.entity_mut(older).remove::<PathAnswer>();
        errands.step();
        let world = errands.scene.app.world();
        assert!(world.get::<PathAnswer>(younger).is_some());
        assert_eq!(world.get::<PathAnswer>(older), None);
        assert_eq!(errands.position(asked), Some(before));
    }
}

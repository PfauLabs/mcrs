use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Query;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_mob_ai::AiPanicCauses;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_ai::MobGoalAppExt;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_goals::GoalSpec;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::OrderId;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_pathfind::MobFlags;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimalGoals;
use mcrs_minecraft_vanilla_mob_ai::LOOK_AROUND;
use mcrs_minecraft_vanilla_mob_ai::LOOK_AT_PLAYER;
use mcrs_minecraft_vanilla_mob_ai::PANIC;
use mcrs_minecraft_vanilla_mob_ai::STROLL;
use mcrs_voxel::BlockStateId;

use crate::pig_mind::pig_mind;

const ERRAND: GoalKey = GoalKey::new("test:errand");
const CACTUS: u32 = 7;

#[derive(Component)]
struct Errand {
    target: PathTarget,
    order: Option<OrderId>,
}

fn run_errands(mut mobs: Query<(&mut Errand, &mut MobGoals, &mut Navigation)>) {
    for (mut errand, mut goals, mut navigation) in &mut mobs {
        goals.want(ERRAND, true);
        if errand.order.is_none() {
            let order = PathOrder::to(errand.target);
            errand.order = goals.go(ERRAND, &mut navigation, order);
        }
    }
}

fn pig_minds(app: &mut App) {
    app.add_plugins(MobAiPlugin::new(pig_mind, PANIC_CAUSES));
}

fn scene(minds: fn(&mut App), flags: ControlFlags) -> (Errands, Entity) {
    let mut errands = Errands::new(1);
    let app = &mut errands.scene.app;
    minds(app);
    app.add_mob_goal::<Errand>(ERRAND, GoalSpec::new(5, flags))
        .add_systems(FixedUpdate, run_errands.in_set(MobSet::Order));
    errands.player([3, 0, 0]);
    let pig = errands.pig(1, [0, 0, 0]);
    errands.step();
    (errands, pig)
}

fn send(errands: &mut Errands, pig: Entity, target: [i32; 3]) {
    errands
        .scene
        .app
        .world_mut()
        .entity_mut(pig)
        .insert(Errand {
            target: Errands::to(target),
            order: None,
        });
}

fn runs(errands: &Errands, pig: Entity, key: GoalKey) -> bool {
    errands
        .scene
        .app
        .world()
        .get::<MobGoals>(pig)
        .is_some_and(|goals| goals.is_running(key))
}

fn step_until(errands: &mut Errands, ticks: u32, done: impl Fn(&Errands) -> bool) -> bool {
    (0..ticks).any(|_| {
        errands.step();
        done(errands)
    })
}

fn sent(errands: &Errands, pig: Entity) -> Option<OrderId> {
    errands.scene.app.world().get::<Errand>(pig)?.order
}

fn result(errands: &Errands, pig: Entity) -> Option<Progress> {
    let navigation = errands.scene.app.world().get::<Navigation>(pig)?;
    Some(navigation.progress(sent(errands, pig)?))
}

fn walk_the_errand(errands: &mut Errands, pig: Entity, case: &str) {
    assert!(
        step_until(errands, 10, |errands| sent(errands, pig).is_some()),
        "{case}: the goal starts"
    );
    assert!(
        step_until(errands, 600, |errands| {
            result(errands, pig) != Some(Progress::Running)
        }),
        "{case}: the order ends"
    );
    assert_eq!(result(errands, pig), Some(Progress::Arrived), "{case}");
}

#[test]
fn plg_005_a_plugin_goal_with_move_walks_to_its_target_and_the_stroll_does_not_replace_it() {
    let (mut errands, pig) = scene(pig_minds, ControlFlags::MOVE);
    assert!(step_until(&mut errands, 3000, |errands| {
        runs(errands, pig, STROLL)
    }));
    send(&mut errands, pig, [8, 0, 8]);
    walk_the_errand(&mut errands, pig, "a stroll was on its way");
    errands.steps(40);
    let arrived = errands.position(pig);
    errands.steps(1200);
    assert_eq!(errands.position(pig), arrived);
    assert_eq!(result(&errands, pig), Some(Progress::Arrived));
}

#[test]
fn plg_006_the_stop_of_the_stroll_does_not_erase_the_result_of_a_plugin_order() {
    let (mut errands, pig) = scene(pig_minds, ControlFlags::NONE);
    assert!(step_until(&mut errands, 3000, |errands| {
        runs(errands, pig, STROLL)
    }));
    send(&mut errands, pig, [8, 0, 8]);
    assert!(step_until(&mut errands, 10, |errands| {
        sent(errands, pig).is_some()
    }));
    assert!(runs(&errands, pig, STROLL));
    let world = errands.scene.app.world_mut();
    world.commands().entity(pig).remove_goal(STROLL);
    world.flush();
    walk_the_errand(&mut errands, pig, "the stroll stops under the order");
    assert!(!runs(&errands, pig, STROLL));
}

#[test]
fn plg_007_a_removed_goal_of_the_mind_does_not_run_until_the_plugin_restores_it() {
    for (key, stays) in [
        (STROLL, None),
        (LOOK_AT_PLAYER, Some(STROLL)),
        (LOOK_AROUND, None),
    ] {
        let (mut errands, pig) = scene(pig_minds, ControlFlags::MOVE);
        let world = errands.scene.app.world_mut();
        let mut commands = world.commands();
        commands.entity(pig).remove_goal(key);
        if let Some(stroll) = stays {
            commands.entity(pig).remove_goal(stroll);
        }
        world.flush();
        errands.steps(10);
        let name = key.name();
        assert!(
            !step_until(&mut errands, 3000, |errands| runs(errands, pig, key)),
            "{name}: removed"
        );
        let world = errands.scene.app.world_mut();
        world.commands().entity(pig).restore_goal(key);
        world.flush();
        assert!(
            step_until(&mut errands, 3000, |errands| runs(errands, pig, key)),
            "{name}: restored"
        );
    }
}

#[test]
fn plg_002_a_plugin_goal_gives_way_to_the_panic_and_its_order_is_dropped() {
    let (mut errands, pig) = scene(pig_minds, ControlFlags::MOVE);
    errands
        .scene
        .app
        .world_mut()
        .insert_resource(AiPanicCauses::<FarmAnimalGoals>::new([CACTUS]));
    send(&mut errands, pig, [14, 0, 14]);
    assert!(step_until(&mut errands, 10, |errands| {
        sent(errands, pig).is_some()
    }));
    errands
        .scene
        .hit(pig, Hit::new(1.0, DamageSource::of(CACTUS)))
        .expect("the pig has a key and a body");
    assert!(step_until(&mut errands, 10, |errands| {
        runs(errands, pig, PANIC)
    }));
    assert!(!runs(&errands, pig, ERRAND));
    assert_eq!(result(&errands, pig), Some(Progress::Dropped));
}

#[test]
fn plg_003_a_mob_with_no_mind_runs_its_plugin_goal() {
    for (case, minds, cleared) in [
        ("no plugin names a mind", (|_| {}) as fn(&mut App), false),
        ("the mind is cleared", pig_minds, true),
    ] {
        let (mut errands, pig) = scene(minds, ControlFlags::MOVE);
        send(&mut errands, pig, [8, 0, 8]);
        if cleared {
            let world = errands.scene.app.world_mut();
            world.commands().entity(pig).clear_mind();
            world.flush();
        }
        walk_the_errand(&mut errands, pig, case);
    }
}

#[test]
fn ani_005_a_panic_picks_water_only_at_a_water_malus_of_0_and_a_stroll_never_picks_it() {
    for (costs, panics) in [
        (None, false),
        (Some(MalusTable::new([(PathType::Water, 0.0)])), true),
    ] {
        let (mut errands, pig) = scene(pig_minds, ControlFlags::MOVE);
        let world = errands.scene.app.world_mut();
        world.insert_resource(AiPanicCauses::<FarmAnimalGoals>::new([CACTUS]));
        world
            .entity_mut(pig)
            .insert(costs.clone().unwrap_or_default());
        let water = errands.blocks.water;
        errands.fill([-12, 0, -12], [12, 0, 12], water).unwrap();
        errands
            .fill([0, 0, 0], [0, 0, 0], BlockStateId::AIR)
            .unwrap();
        assert!(
            !step_until(&mut errands, 1200, |errands| runs(errands, pig, STROLL)),
            "{costs:?}: each candidate of a stroll is water"
        );
        errands
            .scene
            .hit(pig, Hit::new(1.0, DamageSource::of(CACTUS)))
            .expect("the pig has a key and a body");
        assert_eq!(
            step_until(&mut errands, 30, |errands| runs(errands, pig, PANIC)),
            panics,
            "{costs:?}"
        );
    }
}

#[test]
fn a_pig_that_floats_walks_a_path_across_deep_water() {
    let (mut errands, pig) = scene(pig_minds, ControlFlags::MOVE);
    errands
        .scene
        .app
        .world_mut()
        .entity_mut(pig)
        .insert(MobFlags::default().union(MobFlags::FLOAT));
    let (stone, water) = (errands.blocks.stone, errands.blocks.water);
    for (min, max, state) in [
        ([-4, 0, -2], [12, 1, 2], stone),
        ([-3, 0, -1], [11, 1, 1], BlockStateId::AIR),
        ([2, -3, -1], [4, -1, 1], water),
    ] {
        errands.fill(min, max, state).unwrap();
    }
    let floor = errands.position(pig).unwrap().y;
    send(&mut errands, pig, [6, 0, 0]);
    let mut lowest = floor;
    for _ in 0..1200 {
        errands.step();
        lowest = lowest.min(errands.position(pig).unwrap().y);
        if result(&errands, pig).is_some_and(|progress| progress != Progress::Running) {
            break;
        }
    }
    assert_eq!(result(&errands, pig), Some(Progress::Arrived));
    assert!(lowest < floor && lowest > floor - 1.5, "{lowest}");
}

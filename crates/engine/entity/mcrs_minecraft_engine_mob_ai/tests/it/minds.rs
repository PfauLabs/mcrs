use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::Progress;

const EAST: i32 = 9;
const WEST: i32 = -9;

struct Walk<const X: i32>;

impl<const X: i32> MobAi for Walk<X> {
    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: 0.0,
        }
    }

    fn evaluate<W, P>(&mut self, _: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        intents.path = Some(PathIntent::Go(PathOrder::to(Errands::to([X, 0, 0]))));
    }
}

fn pig_walks<const X: i32>(entity_type: EntityType) -> Option<Walk<X>> {
    (entity_type == EntityType::Pig).then_some(Walk)
}

fn no_type<const X: i32>(_: EntityType) -> Option<Walk<X>> {
    None
}

fn errands_with(plugins: fn(&mut App)) -> Errands {
    let mut errands = Errands::new(1);
    plugins(&mut errands.scene.app);
    errands
}

fn side(errands: &Errands, pig: Entity) -> f64 {
    errands
        .position(pig)
        .map_or(0.0, |at| (at.x - 0.5).signum() * f64::from(at.x != 0.5))
}

struct EastForEachPig;

impl Plugin for EastForEachPig {
    fn build(&self, app: &mut App) {
        app.add_plugins(MobAiPlugin::new(no_type::<EAST>, PANIC_CAUSES))
            .add_observer(|add: On<Add<Mob>>, mut commands: Commands| {
                commands.entity(add.event().entity).set_mind(Walk::<EAST>);
            });
    }
}

#[test]
fn ord_010_an_explicit_mind_wins_over_the_mind_of_the_type_in_any_order_of_the_plugins() {
    for (case, plugins, expected) in [
        (
            "the type only",
            (|app| {
                app.add_plugins(MobAiPlugin::new(pig_walks::<WEST>, PANIC_CAUSES));
            }) as fn(&mut App),
            -1.0,
        ),
        (
            "the explicit plugin first",
            |app| {
                app.add_plugins(EastForEachPig)
                    .add_plugins(MobAiPlugin::new(pig_walks::<WEST>, PANIC_CAUSES));
            },
            1.0,
        ),
        (
            "the explicit plugin last",
            |app| {
                app.add_plugins(MobAiPlugin::new(pig_walks::<WEST>, PANIC_CAUSES))
                    .add_plugins(EastForEachPig);
            },
            1.0,
        ),
    ] {
        let mut errands = errands_with(plugins);
        let pig = errands.pig(1, [0, 0, 0]);
        errands.steps(10);
        assert_eq!(side(&errands, pig), expected, "{case}");
    }
}

#[test]
fn ord_010_the_last_explicit_choice_holds_and_the_other_mobs_keep_their_mind() {
    let mut errands = errands_with(|app| {
        app.add_plugins(MobAiPlugin::new(pig_walks::<WEST>, PANIC_CAUSES))
            .add_plugins(MobAiPlugin::new(no_type::<EAST>, PANIC_CAUSES));
    });
    let changed = errands.pig(1, [0, 0, 0]);
    let other = errands.pig(2, [0, 0, 6]);
    let cleared = errands.pig(3, [0, 0, -6]);
    let world = errands.scene.app.world_mut();
    let mut commands = world.commands();
    commands
        .entity(changed)
        .clear_mind()
        .set_mind(Walk::<WEST>)
        .set_mind(Walk::<EAST>);
    commands.entity(cleared).set_mind(Walk::<EAST>).clear_mind();
    world.flush();
    let minds = |errands: &Errands, pig: Entity| {
        let mob = errands.scene.app.world().entity(pig);
        (
            mob.contains::<MobAiState<Walk<WEST>>>(),
            mob.contains::<MobAiState<Walk<EAST>>>(),
            mob.contains::<Navigation>(),
        )
    };
    errands.steps(10);
    for (pig, mind, walks) in [
        (changed, (false, true, true), 1.0),
        (other, (true, false, true), -1.0),
        (cleared, (false, false, true), 0.0),
    ] {
        assert_eq!(minds(&errands, pig), mind);
        assert_eq!(side(&errands, pig), walks);
    }
}

#[test]
fn ord_010_a_mind_that_no_plugin_runs_leaves_the_mob_as_it_was() {
    let mut errands = errands_with(|app| {
        app.add_plugins(MobAiPlugin::new(pig_walks::<WEST>, PANIC_CAUSES));
    });
    let pig = errands.pig(1, [0, 0, 0]);
    let world = errands.scene.app.world_mut();
    world.commands().entity(pig).set_mind(Walk::<EAST>);
    world.flush();
    errands.steps(10);
    assert_eq!(side(&errands, pig), -1.0);
}

#[test]
fn ord_010_the_order_of_a_mob_outlives_its_mind() {
    let mut errands = errands_with(|app| {
        app.add_plugins(MobAiPlugin::new(pig_walks::<WEST>, PANIC_CAUSES));
    });
    let pig = errands.pig(1, [0, 0, 0]);
    errands.steps(10);
    let world = errands.scene.app.world_mut();
    world.commands().entity(pig).clear_mind();
    world.flush();
    assert_eq!(errands.progress(pig), Some(Progress::Running));
    errands.run_until_the_order_ends(pig, 400);
    assert_eq!(errands.progress(pig), Some(Progress::Arrived));
}

#[test]
fn ord_009_a_system_stops_the_mobs_of_a_mind_that_orders_in_each_turn() {
    let mut errands = errands_with(|app| {
        app.add_plugins(MobAiPlugin::new(pig_walks::<WEST>, PANIC_CAUSES))
            .add_systems(
                FixedUpdate,
                (|mut mobs: Query<&mut Navigation>| {
                    for mut navigation in &mut mobs {
                        navigation.stop();
                    }
                })
                .in_set(MobSet::Order),
            );
    });
    let pig = errands.pig(1, [0, 0, 0]);
    for _ in 0..20 {
        errands.step();
        assert_eq!(errands.progress(pig), Some(Progress::Idle));
    }
    assert_eq!(side(&errands, pig), 0.0);
}

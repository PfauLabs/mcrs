use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Command;
use bevy_ecs::system::Commands;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::AttackTargetChange;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_mob_ai::MobGoalAppExt;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_engine_physics_fixtures::mob_start;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::GoalSpec;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::LookIntent;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_mob_view::TargetGoalKind;
use mcrs_minecraft_mob_view::TargetIntent;
use mcrs_minecraft_resource::TagKey;

const EAST: i32 = 9;
const WEST: i32 = -9;

struct Walk<const X: i32>;

impl<const X: i32> MobAi for Walk<X> {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(PANIC_CAUSES);

    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: 0.0,
        }
    }

    fn evaluate<W, P>(
        &mut self,
        _: &Turn<'_, W, P>,
        _: &mut MobGoals,
        intents: &mut Intents,
        _: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        intents.path = Some(PathIntent::Go(PathOrder::to(Errands::to([X, 0, 0]))));
    }

    fn tick<W, P>(&mut self, _: &Turn<'_, W, P>, _: &mut MobGoals, _: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}

fn default_for_pigs<A: MobAi + Send + Sync + 'static>(app: &mut App, mind: fn() -> A) {
    app.add_plugins(MobAiPlugin::<A>::default()).add_observer(
        move |add: On<Add<Mob>>, mobs: Query<&EntityType>, mut commands: Commands| {
            let mob = add.event().entity;
            if mobs.get(mob).is_ok_and(|&kind| kind == EntityType::Pig) {
                commands.entity(mob).set_default_mind(mind());
            }
        },
    );
}

fn pigs_walk<const X: i32>(app: &mut App) {
    default_for_pigs(app, || Walk::<X>);
}

fn runs<const X: i32>(app: &mut App) {
    app.add_plugins(MobAiPlugin::<Walk<X>>::default());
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
        runs::<EAST>(app);
        app.add_observer(|add: On<Add<Mob>>, mut commands: Commands| {
            commands.entity(add.event().entity).set_mind(Walk::<EAST>);
        });
    }
}

#[test]
fn ord_010_an_explicit_mind_wins_over_the_mind_of_the_type_in_any_order_of_the_plugins() {
    for (case, plugins) in [
        (
            "the explicit plugin first",
            (|app| {
                app.add_plugins(EastForEachPig);
                pigs_walk::<WEST>(app);
            }) as fn(&mut App),
        ),
        ("the explicit plugin last", |app| {
            pigs_walk::<WEST>(app);
            app.add_plugins(EastForEachPig);
        }),
    ] {
        let mut errands = errands_with(plugins);
        let pig = errands.pig(1, [0, 0, 0]);
        errands.steps(10);
        assert_eq!(side(&errands, pig), 1.0, "{case}");
    }
}

#[test]
fn ord_010_the_last_explicit_choice_holds_and_the_other_mobs_keep_their_mind() {
    let mut errands = errands_with(|app| {
        pigs_walk::<WEST>(app);
        runs::<EAST>(app);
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
        pigs_walk::<WEST>(app);
    });
    let pig = errands.pig(1, [0, 0, 0]);
    let world = errands.scene.app.world_mut();
    world.commands().entity(pig).set_mind(Walk::<EAST>);
    world.flush();
    errands.steps(10);
    assert_eq!(side(&errands, pig), -1.0);
}

#[test]
fn ord_009_a_system_stops_the_mobs_of_a_mind_that_orders_in_each_turn() {
    let mut errands = errands_with(|app| {
        pigs_walk::<WEST>(app);
        app.add_systems(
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

struct Stare;

impl MobAi for Stare {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(PANIC_CAUSES);

    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: 0.0,
        }
    }

    fn evaluate<W, P>(
        &mut self,
        _: &Turn<'_, W, P>,
        _: &mut MobGoals,
        intents: &mut Intents,
        _: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        intents.look = Some(LookIntent::Around {
            cos: 0.0,
            sin: -1.0,
        });
    }

    fn tick<W, P>(&mut self, _: &Turn<'_, W, P>, _: &mut MobGoals, _: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}

#[test]
fn ord_010_a_mob_that_loses_its_mind_does_not_look_where_the_mind_looked() {
    let mut errands = errands_with(|app| {
        default_for_pigs(app, || Stare);
    });
    let pig = errands.pig(1, [0, 0, 0]);
    let turned = |errands: &Errands| {
        let head = errands.scene.orientation(pig).unwrap();
        (head.head_yaw - head.body_yaw).abs()
    };
    let walk = |errands: &mut Errands| {
        errands.order(pig, Errands::to([14, 0, 0]), 0);
        errands.steps(30);
        turned(errands)
    };
    assert!(walk(&mut errands) > 45.0);
    let world = errands.scene.app.world_mut();
    world.commands().entity(pig).clear_mind();
    world.flush();
    assert_eq!(walk(&mut errands), 0.0);
}

#[test]
fn ord_010_a_mob_without_ai_does_not_evaluate_the_mind_that_a_plugin_gives_it() {
    for (no_ai, progress) in [(false, Progress::Running), (true, Progress::Idle)] {
        let mut errands = errands_with(|app| {
            runs::<EAST>(app);
        });
        let start = mob_start(Errands::block([0, 0, 0]).bottom_centre());
        let key = EntityUuid::from_u128(1);
        let pig = errands
            .scene
            .spawn(EntityId(1), key, start, EntityType::Pig);
        let world = errands.scene.app.world_mut();
        if no_ai {
            world.entity_mut(pig).insert(NoAi(true));
        }
        world.commands().entity(pig).set_mind(Walk::<EAST>);
        world.flush();
        errands.steps(5);
        assert_eq!(errands.progress(pig), Some(progress), "without AI: {no_ai}");
    }
}

#[test]
fn ord_010_a_mob_without_attributes_evaluates_its_mind() {
    let mut errands = errands_with(|app| {
        pigs_walk::<WEST>(app);
    });
    let pig = errands.pig(1, [0, 0, 0]);
    let world = errands.scene.app.world_mut();
    world.entity_mut(pig).remove::<Attributes>();
    errands.steps(10);
    assert_eq!(side(&errands, pig), -1.0);
}

#[test]
fn ord_010_a_change_of_the_mind_takes_away_the_order_of_the_old_mind_and_no_other() {
    for (case, change) in [
        (
            "no mind",
            (|mob| {
                mob.clear_mind();
            }) as fn(&mut EntityCommands),
        ),
        ("another mind", |mob| {
            mob.set_mind(Stare);
        }),
        ("no goals", |mob| {
            mob.remove::<MobGoals>();
        }),
    ] {
        let mut errands = errands_with(|app| {
            pigs_walk::<WEST>(app);
            app.add_plugins(MobAiPlugin::<Stare>::default());
        });
        let led_by_mind = errands.pig(1, [0, 0, 0]);
        let led_by_plugin = errands.pig(2, [0, 0, 6]);
        errands.steps(10);
        assert_eq!(errands.progress(led_by_mind), Some(Progress::Running));
        errands.order(led_by_plugin, Errands::to([4, 0, 6]), 0);
        let world = errands.scene.app.world_mut();
        let mut commands = world.commands();
        change(&mut commands.entity(led_by_mind));
        change(&mut commands.entity(led_by_plugin));
        world.flush();
        assert_eq!(
            errands.progress(led_by_mind),
            Some(Progress::Dropped),
            "{case}"
        );
        assert_eq!(
            errands.progress(led_by_plugin),
            Some(Progress::Running),
            "{case}"
        );
        errands.run_until_the_order_ends(led_by_plugin, 400);
        assert_eq!(
            errands.progress(led_by_plugin),
            Some(Progress::Arrived),
            "{case}"
        );
    }
}

const ERRAND: GoalKey = GoalKey::new("test:errand");

#[derive(Component)]
struct Errand;

#[test]
fn ord_001_an_order_from_before_a_new_navigation_does_not_end_a_later_one() {
    for (case, drop_the_orderer) in [
        (
            "the mind",
            (|mob| {
                mob.clear_mind();
            }) as fn(&mut EntityCommands),
        ),
        ("the plugin goal", |mob| {
            mob.remove::<Errand>();
        }),
    ] {
        let mut errands = errands_with(|app| {
            runs::<EAST>(app);
            app.add_mob_goal::<Errand>(
                ERRAND,
                GoalSpec::new(GoalList::Action, 3, ControlFlags::MOVE),
            );
        });
        let pig = errands.pig(1, [0, 0, 0]);
        let order = PathOrder::to(Errands::to([9, 0, 0]));
        let world = errands.scene.app.world_mut();
        if case == "the mind" {
            world.commands().entity(pig).set_mind(Walk::<EAST>);
        } else {
            world.commands().entity(pig).insert(Errand);
        }
        world.flush();
        if case != "the mind" {
            let mut goals = errands
                .scene
                .app
                .world_mut()
                .get_mut::<MobGoals>(pig)
                .unwrap();
            goals.want(ERRAND, true);
        }
        errands.steps(10);
        let world = errands.scene.app.world_mut();
        if case != "the mind" {
            let mut mobs = world.query::<(&mut MobGoals, &mut Navigation)>();
            let (mut goals, mut navigation) = mobs.get_mut(world, pig).unwrap();
            goals.go(ERRAND, &mut navigation, order).unwrap();
        }
        let (stale, _) = world.get::<Navigation>(pig).unwrap().order().unwrap();
        world.entity_mut(pig).insert(Navigation::default());
        let mut navigation = world.get_mut::<Navigation>(pig).unwrap();
        while navigation.go(order) != stale {}
        drop_the_orderer(&mut world.commands().entity(pig));
        world.flush();
        let navigation = world.get::<Navigation>(pig).unwrap();
        assert_eq!(navigation.progress(stale), Progress::Running, "{case}");
    }
}

const HUNT: GoalKey = GoalKey::new("test:hunt");

#[derive(Component)]
struct Hunt;

#[derive(Resource, Default)]
struct Refuses(bool);

#[derive(Clone, Copy, Debug)]
enum Then {
    NoWish,
    NoComponent,
    AnotherWriter,
    Refused,
    LostThenNewWish,
    MindGoal,
}

struct Rival(EntityUuid);

struct RivalGoal<'a>(EntityUuid, &'a mut Intents);

impl Goals for RivalGoal<'_> {
    fn can_start(&mut self, _: usize) -> bool {
        true
    }

    fn can_continue(&mut self, _: usize) -> bool {
        true
    }

    fn start(&mut self, _: usize) {
        self.1.target = Some(TargetIntent {
            target: Some(self.0),
            goal: TargetGoalKind::Nearest,
        });
    }

    fn stop(&mut self, _: usize) {}

    fn tick(&mut self, _: usize) {}
}

impl MobAi for Rival {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = None;

    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: 0.0,
        }
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        const {
            &[KeyedGoal::new(
                GoalKey::new("test:rival"),
                GoalList::Target,
                0,
                ControlFlags::TARGET,
            )]
        }
    }

    fn evaluate<W, P>(
        &mut self,
        _: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        _: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        goals.evaluate(&mut RivalGoal(self.0, intents), ControlFlags::NONE);
    }

    fn tick<W, P>(&mut self, _: &Turn<'_, W, P>, _: &mut MobGoals, _: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}

fn replace(errands: &mut Errands, mob: Entity, target: Option<EntityUuid>) {
    AttackTargetRequest {
        mob,
        target,
        expected: ExpectedTarget::Any,
        cause: TargetCause::Plugin,
    }
    .apply(errands.scene.app.world_mut());
}

#[test]
fn plg_009_a_goal_of_a_plugin_holds_the_target_that_it_wants() {
    let first = EntityUuid::from_u128(2);
    let second = EntityUuid::from_u128(3);
    for (then, stored, running) in [
        (Then::NoWish, None, false),
        (Then::NoComponent, None, false),
        (Then::AnotherWriter, Some(second), false),
        (Then::Refused, None, false),
        (Then::LostThenNewWish, Some(second), true),
        (Then::MindGoal, Some(first), false),
    ] {
        let mut errands = errands_with(|app| {
            app.init_resource::<Refuses>().add_observer(
                |mut change: On<AttackTargetChange>, refuses: Res<Refuses>| {
                    change.cancelled = refuses.0 && change.to.is_some();
                },
            );
            app.add_plugins(MobAiPlugin::<Rival>::default());
            app.add_mob_goal::<Hunt>(
                HUNT,
                GoalSpec::new(GoalList::Target, 1, ControlFlags::TARGET),
            );
        });
        let pig = errands.pig(1, [0, 0, 0]);
        errands.pig(2, [0, 0, 3]);
        errands.pig(3, [0, 0, -3]);
        errands.scene.app.world_mut().entity_mut(pig).insert(Hunt);
        let target = |errands: &Errands| {
            let mob = errands.scene.app.world().entity(pig);
            mob.get::<AttackTarget>().map(|target| target.get())
        };
        let goals = |errands: &mut Errands, edit: fn(&mut MobGoals, EntityUuid), of| {
            let world = errands.scene.app.world_mut();
            edit(&mut world.get_mut::<MobGoals>(pig).unwrap(), of);
        };
        let want = |goals: &mut MobGoals, of| goals.want_target(HUNT, Some(of));
        goals(&mut errands, want, first);
        errands.steps(5);
        assert_eq!(target(&errands), Some(first), "{then:?}");
        match then {
            Then::NoWish => goals(
                &mut errands,
                |goals, _| goals.want_target(HUNT, None),
                first,
            ),
            Then::NoComponent => {
                errands
                    .scene
                    .app
                    .world_mut()
                    .entity_mut(pig)
                    .remove::<Hunt>();
            }
            Then::AnotherWriter => replace(&mut errands, pig, Some(second)),
            Then::LostThenNewWish => {
                replace(&mut errands, pig, None);
                goals(&mut errands, want, second);
            }
            Then::MindGoal => {
                let world = errands.scene.app.world_mut();
                world.commands().entity(pig).set_mind(Rival(first));
                world.flush();
            }
            Then::Refused => {
                errands.scene.app.world_mut().resource_mut::<Refuses>().0 = true;
                goals(&mut errands, want, second);
            }
        }
        errands.steps(5);
        errands.scene.app.world_mut().resource_mut::<Refuses>().0 = false;
        errands.steps(5);
        let goals = errands.scene.app.world().get::<MobGoals>(pig);
        let held = (
            target(&errands),
            goals.is_some_and(|goals| goals.is_running(HUNT)),
        );
        assert_eq!(held, (stored, running), "{then:?}");
    }
}

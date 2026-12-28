use bevy_app::App;
use bevy_ecs::change_detection::Mut;
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_goals::GoalRefusal;
use mcrs_minecraft_goals::GoalSpec;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_control::Navigation;

use crate::MobAiPlugin;
use crate::mind_commands::edit_goals;
use crate::mind_commands::give_goal_mind;
use crate::no_mind::NoMind;
use crate::target_outbox::plugin_release;

pub trait MobGoalAppExt {
    fn add_mob_goal<G: Component>(&mut self, key: GoalKey, spec: GoalSpec) -> &mut Self;
}

#[derive(Resource, Default)]
struct RegisteredGoals(Vec<GoalKey>);

impl MobGoalAppExt for App {
    fn add_mob_goal<G: Component>(&mut self, key: GoalKey, spec: GoalSpec) -> &mut Self {
        let mut registered = self.world_mut().get_resource_or_init::<RegisteredGoals>();
        if registered.0.contains(&key) {
            tracing::error!(
                goal = key.name(),
                "the mob goal is skipped: another goal has its key"
            );
            return self;
        }
        let Ok(registration) = u32::try_from(registered.0.len()) else {
            return self;
        };
        registered.0.push(key);
        if !self.is_plugin_added::<MobAiPlugin<NoMind>>() {
            self.add_plugins(MobAiPlugin::<NoMind>::default());
        }
        let goal = KeyedGoal { key, spec };
        self.add_observer(move |insert: On<Insert<G>>, mut commands: Commands| {
            commands
                .entity(insert.event().entity)
                .queue(move |mut mob: EntityWorldMut| {
                    if mob.contains::<G>() {
                        give_goal(&mut mob, goal, registration);
                    }
                });
        })
        .add_observer(
            move |remove: On<Remove<G>>,
                  mut mobs: Query<(&mut MobGoals, Option<&mut Navigation>)>,
                  mut commands: Commands| {
                let mob = remove.event().entity;
                if let Ok((mut goals, navigation)) = mobs.get_mut(mob) {
                    goals.remove_system_goal(key, navigation.map(Mut::into_inner), |target| {
                        commands.queue(plugin_release(mob, target));
                    });
                }
            },
        )
    }
}

fn give_goal(mob: &mut EntityWorldMut, goal: KeyedGoal, registration: u32) {
    edit_goals(mob, |goals| {
        match goals.insert_system_goal(goal, registration) {
            Ok(()) => {}
            Err(GoalRefusal::ListFull) => tracing::error!(
                goal = goal.key.name(),
                "the mob does not get the goal: its goal list is full"
            ),
            Err(GoalRefusal::NameTaken(_)) => tracing::error!(
                goal = goal.key.name(),
                "the mob does not get the goal: a goal of its mind has this name"
            ),
        }
    });
    give_goal_mind(mob);
}

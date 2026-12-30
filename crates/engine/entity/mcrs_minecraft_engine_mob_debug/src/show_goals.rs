use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Query;
use mcrs_minecraft_debug_value::DebugGoal;
use mcrs_minecraft_debug_value::DebugGoals;
use mcrs_minecraft_debug_value::GoalName;
use mcrs_minecraft_goals::ListedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_wire::VarInt;

pub(crate) fn attach_goals(
    mobs: Populated<Entity, (With<MobGoals>, Without<DebugGoals>)>,
    mut commands: Commands,
) {
    for mob in &mobs {
        commands.entity(mob).try_insert(DebugGoals::default());
    }
}

pub(crate) fn show_goals(mut mobs: Query<(&MobGoals, &mut DebugGoals)>) {
    for (goals, mut shown) in &mut mobs {
        let listed = || goals.listed().map(debug_goal);
        if !listed().eq(shown.0.iter().cloned()) {
            shown.0.clear();
            shown.0.extend(listed());
        }
    }
}

pub(crate) fn hide_goals(
    mobs: Query<Entity, (With<MobGoals>, With<DebugGoals>)>,
    mut commands: Commands,
) {
    for mob in &mobs {
        commands.entity(mob).try_remove::<DebugGoals>();
    }
}

pub(crate) fn release_goals(removed: On<Remove<MobGoals>>, mut commands: Commands) {
    commands.entity(removed.entity).try_remove::<DebugGoals>();
}

fn debug_goal(listed: ListedGoal) -> DebugGoal {
    DebugGoal {
        priority: VarInt(i32::from(listed.goal.spec.priority)),
        running: listed.running,
        name: GoalName::from(listed.goal.key.name()),
    }
}

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Query;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_debug_value::DebugGoal;
use mcrs_minecraft_debug_value::DebugType;
use mcrs_minecraft_debug_value::DebugUpdate;
use mcrs_minecraft_debug_value::DebugValue;
use mcrs_minecraft_debug_value::GoalName;
use mcrs_minecraft_engine_debug::SetDebugValue;
use mcrs_minecraft_goals::ListedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_wire::VarInt;

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownGoals(Option<Vec<DebugGoal>>);

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoalsChanged(Entity);

pub(crate) fn attach_goals(
    mobs: Populated<Entity, (With<MobGoals>, Without<ShownGoals>)>,
    mut commands: Commands,
) {
    for mob in &mobs {
        commands.entity(mob).try_insert(ShownGoals::default());
    }
}

pub(crate) fn show_goals(
    mut mobs: Query<(Entity, Option<&MobGoals>, &mut ShownGoals)>,
    mut values: MessageWriter<SetDebugValue>,
    mut changed: MessageWriter<GoalsChanged>,
) {
    for (entity, goals, mut shown) in &mut mobs {
        match (goals, &mut shown.0) {
            (None, None) => {}
            (None, held @ Some(_)) => {
                *held = None;
                values.write(clear(entity));
            }
            (Some(goals), Some(held))
                if goals.listed().map(debug_goal).eq(held.iter().cloned()) => {}
            (Some(_), _) => {
                changed.write(GoalsChanged(entity));
            }
        }
    }
}

pub(crate) fn send_goals(
    mut changed: MessageReader<GoalsChanged>,
    mut mobs: Query<(&MobGoals, &mut ShownGoals)>,
    mut values: MessageWriter<SetDebugValue>,
) {
    for &GoalsChanged(entity) in changed.read() {
        if let Ok((goals, mut shown)) = mobs.get_mut(entity) {
            let goals: Vec<DebugGoal> = goals.listed().map(debug_goal).collect();
            if shown.set_if_neq(ShownGoals(Some(goals.clone()))) {
                values.write(SetDebugValue {
                    entity,
                    change: DebugChange::Update(DebugUpdate::Set(DebugValue::Goals(goals))),
                });
            }
        }
    }
}

pub(crate) fn hide_goals(
    mobs: Populated<(Entity, &ShownGoals)>,
    mut values: MessageWriter<SetDebugValue>,
    mut commands: Commands,
) {
    for (entity, shown) in &mobs {
        if shown.0.is_some() {
            values.write(clear(entity));
        }
        commands.entity(entity).try_remove::<ShownGoals>();
    }
}

fn clear(entity: Entity) -> SetDebugValue {
    SetDebugValue {
        entity,
        change: DebugChange::Update(DebugUpdate::Clear(DebugType::GoalSelectors)),
    }
}

fn debug_goal(listed: ListedGoal) -> DebugGoal {
    DebugGoal {
        priority: VarInt(i32::from(listed.goal.spec.priority)),
        running: listed.running,
        name: GoalName::from(listed.goal.key.name()),
    }
}

use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobGoalAppExt;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::GoalSpec;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;

const FOLLOW_OWNER: GoalKey = GoalKey::new("test:follow_owner");

#[derive(Component)]
pub(crate) struct Pet {
    pub(crate) owner: Entity,
    pub(crate) rest: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct PetPlugin;

impl Plugin for PetPlugin {
    fn build(&self, app: &mut App) {
        app.add_mob_goal::<Pet>(
            FOLLOW_OWNER,
            GoalSpec::new(GoalList::Action, 2, ControlFlags::MOVE),
        )
        .add_observer(take_over)
        .add_systems(FixedUpdate, follow_owner.in_set(MobSet::Order));
    }
}

fn take_over(add: On<Add<Pet>>, mut commands: Commands) {
    commands.entity(add.event().entity).clear_mind();
}

fn follow_owner(
    owners: Query<(&Transform, &EntityUuid)>,
    mut pets: Query<(&mut Pet, &Body, &mut MobGoals, &mut Navigation)>,
) {
    for (mut pet, body, mut goals, mut navigation) in &mut pets {
        goals.want(FOLLOW_OWNER, true);
        if pet.rest > 0 {
            pet.rest -= 1;
            continue;
        }
        let Ok((at, &owner)) = owners.get(pet.owner) else {
            continue;
        };
        let distance = at.translation.distance(body.state().position);
        if distance > 4.0 && navigation.order().is_none() {
            let mut order = PathOrder::to(PathTarget::Entity(owner));
            order.reach = 2;
            if goals.go(FOLLOW_OWNER, &mut navigation, order).is_some() {
                pet.rest = 20;
            }
        }
    }
}

#[derive(Component)]
pub(crate) struct Halted;

#[derive(Clone, Copy)]
pub(crate) struct HaltPlugin;

impl Plugin for HaltPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, halt.in_set(MobSet::Override));
    }
}

fn halt(mut mobs: Query<&mut Navigation, With<Halted>>) {
    for mut navigation in &mut mobs {
        navigation.stop();
    }
}

use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;

#[derive(Component)]
pub(crate) struct Pet {
    pub(crate) owner: Entity,
    pub(crate) rest: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct PetPlugin;

impl Plugin for PetPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(take_over)
            .add_systems(FixedUpdate, follow_owner.in_set(MobSet::Order));
    }
}

fn take_over(add: On<Add<Pet>>, mut commands: Commands) {
    commands.entity(add.event().entity).clear_mind();
}

fn follow_owner(
    owners: Query<(&Transform, &EntityUuid)>,
    mut pets: Query<(&mut Pet, &Body, &mut Navigation)>,
) {
    for (mut pet, body, mut navigation) in &mut pets {
        if pet.rest > 0 {
            pet.rest -= 1;
            continue;
        }
        let Ok((at, &owner)) = owners.get(pet.owner) else {
            continue;
        };
        let distance = at.translation.distance(body.state().position);
        if distance > 4.0 && navigation.progress() != Progress::Running {
            let mut order = PathOrder::to(PathTarget::Entity(owner));
            order.reach = 2;
            navigation.go(order);
            pet.rest = 20;
        }
    }
}

#[derive(Component)]
pub(crate) struct Halted;

#[derive(Clone, Copy)]
pub(crate) struct HaltPlugin;

impl Plugin for HaltPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, halt.after(MobSet::Order).before(MobSet::Walk));
    }
}

fn halt(mut mobs: Query<&mut Navigation, With<Halted>>) {
    for mut navigation in &mut mobs {
        navigation.stop();
    }
}

use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::world::World;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::PathFailure;
use mcrs_minecraft_mob_view::PathOrder;

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq)]
pub struct PathOrderRequest {
    #[event_target]
    pub mob: Entity,
    pub order: PathOrder,
    pub cancelled: bool,
}

pub(crate) fn path_orders_observed(world: &World) -> bool {
    world
        .event_key::<PathOrderRequest>()
        .and_then(|key| world.observers().try_get_observers(key))
        .is_some_and(|observers| {
            !observers.global_observers().is_empty() || !observers.entity_observers().is_empty()
        })
}

pub(crate) fn check_path_orders(
    mobs: Query<(Entity, &EntityUuid, &Navigation)>,
    mut ordered: Local<Vec<(EntityUuid, Entity)>>,
    mut commands: Commands,
) {
    ordered.extend(
        mobs.iter()
            .filter(|(_, _, navigation)| navigation.unchecked_order().is_some())
            .map(|(mob, &uuid, _)| (uuid, mob)),
    );
    ordered.sort_unstable();
    for (_, mob) in ordered.drain(..) {
        commands.queue(move |world: &mut World| check_path_order(world, mob));
    }
}

fn check_path_order(world: &mut World, mob: Entity) {
    let Some((id, &order)) = world
        .get::<Navigation>(mob)
        .and_then(Navigation::unchecked_order)
    else {
        return;
    };
    let mut request = PathOrderRequest {
        mob,
        order,
        cancelled: false,
    };
    world.trigger_ref(&mut request);
    let answer = if request.cancelled {
        Err(PathFailure::Refused)
    } else {
        Ok(request.order)
    };
    if answer != Ok(order)
        && let Some(mut navigation) = world.get_mut::<Navigation>(mob)
    {
        navigation.answer_check(id, answer);
    }
}

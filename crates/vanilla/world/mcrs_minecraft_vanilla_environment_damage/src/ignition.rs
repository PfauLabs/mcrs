use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_environment_damage::{FireTicks, IgnitionOffer};

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ignition {
    #[event_target]
    pub entity: Entity,
    pub ticks: i32,
    pub cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OfferIgnition {
    pub(crate) entity: Entity,
    pub(crate) offer: IgnitionOffer,
}

impl Command for OfferIgnition {
    type Out = ();

    fn apply(self, world: &mut World) {
        let entity = self.entity;
        if world.get_entity(entity).is_err() {
            return;
        }
        let mut ignition = Ignition {
            entity,
            ticks: self.offer.ticks(),
            cancelled: false,
        };
        world.trigger_ref(&mut ignition);
        let fire = self
            .offer
            .settle((!ignition.cancelled).then_some(ignition.ticks));
        let Ok(mut burning) = world.get_entity_mut(entity) else {
            return;
        };
        if let Some(mut ticks) = burning.get_mut::<FireTicks>() {
            ticks.set_if_neq(fire);
        } else if fire.is_burning() {
            burning.insert(fire);
        }
    }
}

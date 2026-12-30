use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_environment_damage::{FireContact, FireTicks, Flammability};

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ignition {
    #[event_target]
    pub entity: Entity,
    pub ticks: i16,
    pub cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FireTouch {
    pub(crate) entity: Entity,
    pub(crate) before: FireTicks,
    pub(crate) contact: FireContact,
    pub(crate) flammability: Flammability,
    pub(crate) key: EntityUuid,
    pub(crate) tick: u64,
}

impl FireTouch {
    fn apply_to(self, ignition: impl FnOnce(i16) -> Option<i16>) -> FireTicks {
        let mut fire = self.before;
        fire.touch(
            self.contact,
            self.flammability,
            &self.key,
            self.tick,
            ignition,
        );
        fire
    }

    pub(crate) fn without_ignition(self) -> Option<FireTicks> {
        let mut offered = false;
        let fire = self.apply_to(|ticks| {
            offered = true;
            Some(ticks)
        });
        (!offered).then_some(fire)
    }
}

impl Command for FireTouch {
    type Out = ();

    fn apply(self, world: &mut World) {
        let entity = self.entity;
        if world.get_entity(entity).is_err() {
            return;
        }
        let fire = self.apply_to(|ticks| {
            let mut ignition = Ignition {
                entity,
                ticks,
                cancelled: false,
            };
            world.trigger_ref(&mut ignition);
            (!ignition.cancelled).then_some(ignition.ticks)
        });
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

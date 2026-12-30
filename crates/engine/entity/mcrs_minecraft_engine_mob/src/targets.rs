use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::Mob;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTarget(EntityUuid);

impl AttackTarget {
    #[must_use]
    pub const fn get(self) -> EntityUuid {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetCause {
    HurtBy,
    Nearest,
    Alert,
    Anger,
    Plugin,
    Mind,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedTarget {
    Any,
    Stored(Option<EntityUuid>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTargetRequest {
    pub mob: Entity,
    pub target: Option<EntityUuid>,
    pub expected: ExpectedTarget,
    pub cause: TargetCause,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTargetChange {
    #[event_target]
    pub mob: Entity,
    pub from: Option<EntityUuid>,
    pub to: Option<EntityUuid>,
    pub cause: TargetCause,
    pub cancelled: bool,
}

impl Command for AttackTargetRequest {
    type Out = ();

    fn apply(self, world: &mut World) {
        let Self {
            mob,
            target,
            expected,
            cause,
        } = self;
        if world.get::<Mob>(mob).is_none() {
            return;
        }
        let from = world.get::<AttackTarget>(mob).map(|held| held.get());
        let outdated = matches!(expected, ExpectedTarget::Stored(stored) if stored != from);
        if from == target || outdated {
            return;
        }
        let mut change = AttackTargetChange {
            mob,
            from,
            to: target,
            cause,
            cancelled: false,
        };
        world.trigger_ref(&mut change);
        if !change.cancelled
            && change.to != from
            && let Ok(mut mob) = world.get_entity_mut(mob)
        {
            match change.to {
                Some(target) => mob.insert(AttackTarget(target)),
                None => mob.remove::<AttackTarget>(),
            };
        }
    }
}

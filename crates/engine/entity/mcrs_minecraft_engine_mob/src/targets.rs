use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTarget(Option<EntityUuid>);

impl AttackTarget {
    #[must_use]
    pub const fn get(self) -> Option<EntityUuid> {
        self.0
    }

    pub(crate) const fn new(target: Option<EntityUuid>) -> Self {
        Self(target)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetCause {
    Goal,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetSwitch {
    pub from: Option<EntityUuid>,
    pub to: Option<EntityUuid>,
    pub cause: TargetCause,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTargetChange {
    #[event_target]
    mob: Entity,
    switch: TargetSwitch,
    pub cancelled: bool,
}

impl AttackTargetChange {
    #[must_use]
    pub const fn switch(&self) -> TargetSwitch {
        self.switch
    }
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
        let Some(&held) = world.get::<AttackTarget>(mob) else {
            return;
        };
        let from = held.get();
        let outdated = matches!(expected, ExpectedTarget::Stored(stored) if stored != from);
        if from == target || outdated {
            return;
        }
        let mut change = AttackTargetChange {
            mob,
            switch: TargetSwitch {
                from,
                to: target,
                cause,
            },
            cancelled: false,
        };
        world.trigger_ref(&mut change);
        if !change.cancelled
            && let Ok(mut mob) = world.get_entity_mut(mob)
        {
            mob.insert(AttackTarget::new(change.switch().to));
        }
    }
}

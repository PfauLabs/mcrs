use bevy_ecs::entity::Entity;
use bevy_ecs::event::{EntityEvent, Event};
use bevy_ecs::prelude::Commands;
use bevy_ecs::world::World;
use bytes::Bytes;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::table::{Row, Visit};
use mcrs_minecraft_wire::Decode;
use std::marker::PhantomData;
use tracing::error;

#[derive(EntityEvent)]
pub struct Received<R: Row> {
    pub entity: Entity,
    data: Bytes,
    row: PhantomData<fn() -> R>,
}

impl<R: Row> Received<R> {
    pub fn new(entity: Entity, data: Bytes) -> Self {
        Self {
            entity,
            data,
            row: PhantomData,
        }
    }

    pub fn data(&self) -> &Bytes {
        &self.data
    }

    pub fn packet(&self) -> Option<R::Packet<'_>> {
        let mut r = &self.data[..];
        match R::Packet::decode(&mut r) {
            Ok(packet) if r.is_empty() => Some(packet),
            Ok(_) => {
                error!("{}: {} bytes left over", R::Packet::NAME, r.len());
                None
            }
            Err(fault) => {
                error!("{}: {fault:#}", R::Packet::NAME);
                None
            }
        }
    }
}

impl<R: Row> std::fmt::Debug for Received<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Received")
            .field("entity", &self.entity)
            .field("row", &R::Packet::NAME)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy)]
pub struct Trigger {
    name: &'static str,
    raise: fn(&mut Commands, Entity, Bytes),
    observed: fn(&World) -> bool,
}

impl Trigger {
    pub fn of<R: Row>() -> Self {
        Self {
            name: R::Packet::NAME,
            raise: |commands, entity, data| {
                commands.trigger(Received::<R>::new(entity, data));
            },
            observed: is_observed_event::<Received<R>>,
        }
    }

    pub fn raise(self, mut commands: Commands, entity: Entity, data: Bytes) {
        (self.raise)(&mut commands, entity, data);
    }

    pub(crate) fn is_observed(self, world: &World) -> bool {
        (self.observed)(world)
    }
}

fn is_observed_event<E: Event>(world: &World) -> bool {
    world
        .event_key::<E>()
        .and_then(|key| world.observers().try_get_observers(key))
        .is_some_and(|observers| {
            !observers.global_observers().is_empty()
                || !observers.component_observers().is_empty()
                || !observers.entity_observers().is_empty()
        })
}

impl std::fmt::Debug for Trigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Trigger").field(&self.name).finish()
    }
}

pub struct Triggers {
    pub(crate) nbt_budget: Budget,
}

impl Visit for Triggers {
    type Output = mcrs_minecraft_wire::Result<Trigger>;

    fn row<R: Row>(&mut self, packet: &R::Packet<'_>) -> Self::Output {
        packet.charge_nbt(&mut self.nbt_budget)?;
        Ok(Trigger::of::<R>())
    }
}
